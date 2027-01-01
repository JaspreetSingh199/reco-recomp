int recoil_d3d2_target_draw(struct gpu_target *t, const struct gpu_draw *draws, size_t draw_count,
                            int clip_x, int clip_y, int clip_width, int clip_height,
                            uint32_t clear_color, float clear_depth, const uint16_t *depth_seed, size_t depth_count,
                            uint8_t *rgba, uint16_t *depth_out, size_t depth_out_count,
                            uint64_t *timings, char *error, size_t error_size) {
    uint64_t draw_start = timings ? monotonic_ns() : 0;
    int width = t->width, height = t->height;
    if (clip_x < 0 || clip_y < 0 || clip_width <= 0 || clip_height <= 0 ||
        clip_width > width || clip_height > height || clip_x > width-clip_width || clip_y > height-clip_height) {
        snprintf(error, error_size, "invalid GPU clip rectangle");
        return 0;
    }
    if ((depth_seed==NULL && depth_count!=0) ||
        (depth_seed!=NULL && (depth_count!=(size_t)width*(size_t)height || clear_depth!=1.0f))) {
        snprintf(error,error_size,"invalid depth seed");
        return 0;
    }
    if ((!depth_out && depth_out_count) || (depth_out && (!t->depth_read_mode ||
        depth_out_count!=(size_t)clip_width*(size_t)clip_height))) {
        snprintf(error,error_size,"invalid depth readback request");
        return 0;
    }
    struct egl_binding previous = current_binding();
    if (previous.context != EGL_NO_CONTEXT &&
        !eglMakeCurrent(previous.display, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT)) {
        snprintf(error, error_size, "EGL release presenter binding failed (%#x)", eglGetError());
        return 0;
    }
    if (!eglBindAPI(EGL_OPENGL_ES_API) ||
        !eglMakeCurrent(t->display, t->surface, t->surface, t->context)) {
        snprintf(error, error_size, "EGL bind draw target failed (%#x)", eglGetError());
        restore_binding(previous);
        return 0;
    }
    int depth_failed=0;
    int packed_depth=depth_out && t->depth_read_mode==2;
    if(packed_depth && !prepare_depth_pack(t)){
        fprintf(stderr,"D3D2_DEPTH_PACK unavailable: exact Z16 FBO/packing probe failed\n");
        t->depth_read_mode=t->replay_available?3:0;
        packed_depth=0;depth_failed=1;
    }
    int replay_depth=depth_out && !depth_failed && t->depth_read_mode==3;
    if(replay_depth && !probe_depth_replay(t)){
        fprintf(stderr,"D3D2_DEPTH_REPLAY unavailable: exact D16 raster probe failed\n");
        t->depth_read_mode=0;replay_depth=0;depth_failed=1;
    }
    GLboolean normal_dither=glIsEnabled(GL_DITHER);
    const char *diagnostic=getenv("RECOIL_D3D2_DIAGNOSTIC");
    /* "all" deliberately changes the scissor and depth state outside the
     * supported rendering contract; don't publish a replay for it. */
    if(replay_depth && diagnostic && !strcmp(diagnostic,"all")){replay_depth=0;depth_failed=1;t->depth_read_mode=0;}
    GLenum gl_error=GL_NO_ERROR;
    uint64_t readback_start=0,readback_time=0;
    for(int pass=0;pass<1+replay_depth;pass++){
    const int encode=pass!=0;
    const struct gpu_uniforms *u=encode?&t->replay:&t->normal;
    glBindFramebuffer(GL_FRAMEBUFFER,packed_depth?t->depth_fbo:(replay_depth?t->replay_fbo:0));
    glActiveTexture(GL_TEXTURE0);glBindTexture(GL_TEXTURE_2D,0);
    glUseProgram(encode?t->replay_program:t->program);glUniform2f(u->u_size,(float)width,(float)height);
    glViewport(0,0,width,height);glDepthMask(GL_TRUE);glDisable(GL_CULL_FACE);glDisable(GL_BLEND);
    glDisable(GL_SCISSOR_TEST);
    if(encode){glDisable(GL_DITHER);clear_encoded_depth(clear_depth);}
    else {
        glColorMask(GL_TRUE,GL_TRUE,GL_TRUE,GL_TRUE);
        glClearColor(((clear_color>>16)&255)/255.0f,((clear_color>>8)&255)/255.0f,((clear_color>>0)&255)/255.0f,((clear_color>>24)&255)/255.0f);
    }
    glClearDepthf(clear_depth);glClear(GL_COLOR_BUFFER_BIT|GL_DEPTH_BUFFER_BIT);
    glEnable(GL_SCISSOR_TEST);
    glScissor(clip_x,height-clip_y-clip_height,clip_width,clip_height);
    if(depth_seed && !(packed_depth && t->depth_upload_enabled &&
            seed_depth_texture(t,depth_seed,clip_x,clip_y,clip_width,clip_height)))
        seed_guest_depth(t,depth_seed,clip_x,clip_y,clip_width,clip_height,u,encode);
    glActiveTexture(GL_TEXTURE0);glUniform1i(u->u_tex,0);
    /* State is local to this scene: clear/setup and diagnostic overrides may
     * change GL state, so never trust cached values across scenes or diagnostics. */
    const struct gpu_state *prior = NULL;
    int prior_textured = -1;
    GLuint bound_texture = 0, bound_alpha_texture = 0;
    int active_clip[4]={clip_x,clip_y,clip_width,clip_height};
    for (size_t i = 0; i < draw_count; ++i) {
    const int *clip=draws[i].clip;
    if (clip[0]!=active_clip[0] || clip[1]!=active_clip[1] || clip[2]!=active_clip[2] || clip[3]!=active_clip[3]) {
        glScissor(clip[0],height-clip[1]-clip[3],clip[2],clip[3]);
        memcpy(active_clip,clip,sizeof active_clip);
    }
    if (draws[i].clear_flags) {
        GLbitfield mask=0;
        if (!encode && (draws[i].clear_flags & 1)) {
            uint32_t color=draws[i].clear_color;
            glColorMask(GL_TRUE,GL_TRUE,GL_TRUE,GL_TRUE);
            glClearColor(((color>>16)&255)/255.0f,((color>>8)&255)/255.0f,(color&255)/255.0f,((color>>24)&255)/255.0f);
            mask |= GL_COLOR_BUFFER_BIT;
        }
        if (draws[i].clear_flags & 2) {
            glDepthMask(GL_TRUE);
            glClearDepthf(1.0f);
            mask |= GL_DEPTH_BUFFER_BIT;
            if(encode){clear_encoded_depth(1.0f);mask|=GL_COLOR_BUFFER_BIT;}
        }
        glClear(mask);
        prior=NULL;
        continue;
    }
    const struct gpu_vertex *vertices = draws[i].vertices;
    size_t count = draws[i].count, index_count = draws[i].index_count;
    const uint16_t *indices = draws[i].indices;
    int topology = draws[i].topology;
    const struct gpu_state *s = &draws[i].state;
    // GL performs no depth writes with depth test off, or mask false.
    if(encode && (!s->depth || !s->depth_write || (diagnostic && !strcmp(diagnostic,"depth"))))continue;
    if (!encode && (!prior || prior->dither != s->dither)) {
        if (s->dither) glEnable(GL_DITHER); else glDisable(GL_DITHER);
    }
    if (!prior || prior->depth != s->depth) {
        if (s->depth) glEnable(GL_DEPTH_TEST); else glDisable(GL_DEPTH_TEST);
    }
    if (!prior || prior->depth_write != s->depth_write) glDepthMask(s->depth_write ? GL_TRUE : GL_FALSE);
    if (!prior || prior->depth_func != s->depth_func) glDepthFunc((GLenum)s->depth_func);
    if (!encode && (!prior || prior->blend != s->blend)) {
        if (s->blend) glEnable(GL_BLEND); else glDisable(GL_BLEND);
    }
    if(encode)glDisable(GL_BLEND);
    if (!prior) glBlendEquation(GL_FUNC_ADD);
    if (!prior || prior->src_blend != s->src_blend || prior->dst_blend != s->dst_blend)
        glBlendFunc((GLenum)s->src_blend,(GLenum)s->dst_blend);
    if (!prior || prior->cull != s->cull) {
        if (s->cull) {
            glEnable(GL_CULL_FACE);
            glFrontFace(GL_CCW);
            glCullFace((GLenum)s->cull);
        } else glDisable(GL_CULL_FACE);
    }
    glVertexAttribPointer(0,4,GL_FLOAT,GL_FALSE,sizeof(*vertices),vertices);
    glVertexAttribPointer(1,4,GL_UNSIGNED_BYTE,GL_TRUE,sizeof(*vertices),(const char *)vertices+offsetof(struct gpu_vertex,r));
    glVertexAttribPointer(2,2,GL_FLOAT,GL_FALSE,sizeof(*vertices),(const char *)vertices+offsetof(struct gpu_vertex,u));
    glVertexAttribPointer(3,1,GL_FLOAT,GL_FALSE,sizeof(*vertices),(const char *)vertices+offsetof(struct gpu_vertex,fog_factor));
    if (!prior) {
        glEnableVertexAttribArray(0); glEnableVertexAttribArray(1);
        glEnableVertexAttribArray(2); glEnableVertexAttribArray(3);
    }
    if (!prior || prior->color_key != s->color_key) glUniform1i(u->u_color_key,s->color_key);
    if (!prior || prior->texture_blend != s->texture_blend) glUniform1i(u->u_texture_blend,s->texture_blend);
    if (!prior || prior->alpha_test != s->alpha_test) glUniform1i(u->u_alpha_test,s->alpha_test);
    if (!prior || prior->alpha_func != s->alpha_func) glUniform1i(u->u_alpha_func,s->alpha_func);
    if (!prior || prior->alpha_ref != s->alpha_ref) glUniform1f(u->u_alpha_ref,(float)s->alpha_ref);
    if (!prior || prior->fog != s->fog) glUniform1i(u->u_fog,s->fog);
    if (!prior || prior->fog_color != s->fog_color)
        glUniform3f(u->u_fog_color,((s->fog_color>>16)&255)/255.0f,((s->fog_color>>8)&255)/255.0f,(s->fog_color&255)/255.0f);
    GLuint texture=0, alpha_texture=0;
    int transient_texture=0;
    int textured=draws[i].texture != NULL;
    if (!prior || prior_textured != textured) glUniform1i(u->u_textured,textured);
    if (draws[i].texture) {
        uint64_t upload_start = timings ? monotonic_ns() : 0;
        uint64_t id = draws[i].texture_id;
        int tw=draws[i].tex_width, th=draws[i].tex_height;
        const int separate_alpha=s->color_key>=3;
        const size_t channels=separate_alpha?5u:4u;
        size_t bytes=0, texels=0;
        if(tw>0 && th>0 && (size_t)tw<=SIZE_MAX/channels/(size_t)th) {
            texels=(size_t)tw*(size_t)th;
            bytes=texels*channels;
        }
        if(!bytes || bytes>TEXTURE_CACHE_BUDGET)id=0;
        struct cached_texture *entry = id ? texture_slot(t,id) : NULL;
        /* Same snapshot ID can be drawn with either filter; an encoding
         * change invalidates the cached GL representation. */
        int upload = !entry || entry->id != id || !entry->name ||
            (!!entry->alpha_name != separate_alpha);
        uint8_t *planes=NULL;
        if (upload) {
            if(s->color_key==3) {
                if(!bytes || !(planes=malloc(bytes))) {
                    snprintf(error,error_size,"keyed alpha plane allocation failed");
                    restore_binding(previous);
                    return 0;
                }
                /* Snapshot key=0, native alpha-zero=1, alpha-one=255.
                 * Both planes receive identical sampler state. */
                for(size_t j=0;j<texels;j++){
                    const uint8_t *p=draws[i].texture+j*4;
                    uint8_t *q=planes+j*4;
                    q[0]=p[3]?p[0]:0; q[1]=p[3]?p[1]:0; q[2]=p[3]?p[2]:0;
                    q[3]=p[3]?255:0;
                    planes[texels*4+j]=p[3]>1?255:0;
                }
            }
            t->uploads++;
            if(!entry)t->transient_uploads++;
            if(entry){
                evict_texture(t,entry);
                while(t->texture_bytes>TEXTURE_CACHE_BUDGET-bytes){
                    struct cached_texture *old=NULL;
                    for(size_t j=0;j<TEXTURE_CACHE_SLOTS;j++){
                        struct cached_texture *e=&t->textures[j];
                        if(e->name && (!old || e->used<old->used))old=e;
                    }
                    if(!old)break;
                    evict_texture(t,old);
                }
            }
            glGenTextures(1, &texture);
            if(separate_alpha)glGenTextures(1,&alpha_texture);
            if(!texture || (separate_alpha && !alpha_texture)){
                if(texture)glDeleteTextures(1,&texture);
                if(alpha_texture)glDeleteTextures(1,&alpha_texture);
                free(planes);
                snprintf(error,error_size,"keyed texture object allocation failed");
                restore_binding(previous);
                return 0;
            }
            if (entry) {
                *entry = (struct cached_texture){.id=id, .name=texture,.alpha_name=alpha_texture,.bytes=bytes};
                t->texture_bytes+=bytes;
            }
        } else {
            t->hits++;
            texture = entry->name;
            alpha_texture=entry->alpha_name;
        }
        if(entry)entry->used=++t->clock;
        transient_texture=!entry;
        const int change_min=upload || entry->min_filter!=s->min_filter;
        const int change_mag=upload || entry->mag_filter!=s->mag_filter;
        const int change_u=upload || entry->address_u!=s->address_u;
        const int change_v=upload || entry->address_v!=s->address_v;
        /* Keep the ordinary single-texture path and binding reuse. */
        if (upload || bound_texture != texture) glBindTexture(GL_TEXTURE_2D, texture);
        bound_texture=texture;
        if(change_min)glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MIN_FILTER,s->min_filter);
        if(change_mag)glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MAG_FILTER,s->mag_filter);
        if(change_u)glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_WRAP_S,s->address_u);
        if(change_v)glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_WRAP_T,s->address_v);
        const uint8_t *upload_pixels=planes?planes:draws[i].texture;
        if (upload) glTexImage2D(GL_TEXTURE_2D,0,GL_RGBA,tw,th,0,GL_RGBA,GL_UNSIGNED_BYTE,upload_pixels);
        if(separate_alpha) {
            glActiveTexture(GL_TEXTURE1);
            if(upload || bound_alpha_texture!=alpha_texture)glBindTexture(GL_TEXTURE_2D,alpha_texture);
            bound_alpha_texture=alpha_texture;
            if(change_min)glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MIN_FILTER,s->min_filter);
            if(change_mag)glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MAG_FILTER,s->mag_filter);
            if(change_u)glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_WRAP_S,s->address_u);
            if(change_v)glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_WRAP_T,s->address_v);
            if(upload){
                glPixelStorei(GL_UNPACK_ALIGNMENT,1);
                glTexImage2D(GL_TEXTURE_2D,0,GL_ALPHA,tw,th,0,GL_ALPHA,GL_UNSIGNED_BYTE,upload_pixels+texels*4);
                glPixelStorei(GL_UNPACK_ALIGNMENT,4);
            }
            glActiveTexture(GL_TEXTURE0);
        }
        free(planes);
        if(entry){
            entry->min_filter=s->min_filter; entry->mag_filter=s->mag_filter;
            entry->address_u=s->address_u; entry->address_v=s->address_v;
        }
        if (timings) timings[0] += monotonic_ns() - upload_start;
    }
    /* Explicit diagnostic only: isolate fragment rejection without changing defaults. */
    if (diagnostic && (!strcmp(diagnostic,"depth") || !strcmp(diagnostic,"all"))) glDisable(GL_DEPTH_TEST);
    if (diagnostic && (!strcmp(diagnostic,"cull") || !strcmp(diagnostic,"all"))) glDisable(GL_CULL_FACE);
    if (diagnostic && !strcmp(diagnostic,"alpha")) glUniform1i(u->u_alpha_test,0);
    if (diagnostic && !strcmp(diagnostic,"blend")) glDisable(GL_BLEND);
    if (diagnostic && !strcmp(diagnostic,"key")) glUniform1i(u->u_color_key,0);
    if (diagnostic && !strcmp(diagnostic,"fog")) glUniform1i(u->u_fog,0);
    if (diagnostic && (!strcmp(diagnostic,"all"))) {
        glDisable(GL_SCISSOR_TEST); glDisable(GL_BLEND);
        glUniform1i(u->u_alpha_test,0);
        glUniform1i(u->u_color_key,0);
        glUniform1i(u->u_fog,0);
        glUniform1i(u->u_textured,0);
        glDisableVertexAttribArray(1); glVertexAttrib4f(1,1,0,1,1);
    }
    if (indices) glDrawElements((GLenum)topology,(GLsizei)index_count,GL_UNSIGNED_SHORT,indices);
    else glDrawArrays((GLenum)topology,0,(GLsizei)count);
    if (texture && transient_texture) {
        glDeleteTextures(1,&texture);
        if(alpha_texture){glDeleteTextures(1,&alpha_texture);bound_alpha_texture=0;}
        bound_texture=0;
    }
    prior=diagnostic ? NULL : s;
    prior_textured=textured;
    }
    glDisable(GL_SCISSOR_TEST);
    readback_start=timings?monotonic_ns():0;
    if(!encode){
        glReadPixels(0,0,width,height,GL_RGBA,GL_UNSIGNED_BYTE,rgba);
        gl_error=glGetError();
        normal_dither=glIsEnabled(GL_DITHER);
    }else{
        size_t count=(size_t)clip_width*(size_t)clip_height;
        if(count>SIZE_MAX/4 || !reserve_depth_scratch(t,count*4)){depth_failed=1;}
        else{
            glReadPixels(clip_x,height-clip_y-clip_height,clip_width,clip_height,
                         GL_RGBA,GL_UNSIGNED_BYTE,t->depth_pack_pixels);
            if(glGetError()!=GL_NO_ERROR)depth_failed=1;
            else for(size_t k=0;k<count;k++)depth_out[k]=(uint16_t)(t->depth_pack_pixels[k*4]|((uint16_t)t->depth_pack_pixels[k*4+1]<<8));
        }
        if(normal_dither)glEnable(GL_DITHER);
        if(depth_failed){
            t->depth_read_mode=0;t->replay_available=0;
            fprintf(stderr,"D3D2_DEPTH_REPLAY disabled: depth replay failed\n");
        }
    }
    if(timings)readback_time+=monotonic_ns()-readback_start;
    if(gl_error!=GL_NO_ERROR)break;
    }
    if (++t->scenes % 120 == 0 && getenv("RECOIL_HW_PROFILE")) {
        fprintf(stderr,"HW_TEXTURE_CACHE scenes=%llu hits=%llu uploads=%llu transient=%llu evictions=%llu bytes=%zu\n",
            (unsigned long long)t->scenes,(unsigned long long)t->hits,
            (unsigned long long)t->uploads,(unsigned long long)t->transient_uploads,(unsigned long long)t->evictions,t->texture_bytes);
        t->hits=t->uploads=t->transient_uploads=t->evictions=0;
    }
    uint64_t export_start=timings?monotonic_ns():0;
    if (packed_depth && gl_error==GL_NO_ERROR) {
        if(!pack_depth_region(t,clip_x,height-clip_y-clip_height,clip_width,clip_height,depth_out)){
            fprintf(stderr,"D3D2_DEPTH_PACK disabled: depth export failed\n");
            drop_depth_pack(t);
            t->depth_read_mode=t->replay_available?3:0;depth_failed=1;
        }
    } else if (depth_out && !replay_depth && !depth_failed && gl_error==GL_NO_ERROR) {
        /* NV_read_depth permits ushort depth reads. Odd-width clips are
         * tightly packed; restore default alignment for later color reads. */
        glPixelStorei(GL_PACK_ALIGNMENT,1);
        glReadPixels(clip_x,height-clip_y-clip_height,clip_width,clip_height,
                     GL_DEPTH_COMPONENT,GL_UNSIGNED_SHORT,depth_out);
        glPixelStorei(GL_PACK_ALIGNMENT,4);
        if (glGetError()!=GL_NO_ERROR) {
            /* The Rust caller may retry the same uncommitted scene
             * with the independently probed portable depth path. Never
             * publish incomplete samples from the rejected direct read. */
            t->depth_read_mode=t->depth_pack_fallback?2:(t->replay_available?3:0);
            t->depth_pack_fallback=0;
            depth_failed=1;
        }
    }
    glBindFramebuffer(GL_FRAMEBUFFER,0);
    if (timings) {
        timings[2] = readback_time;
        /* Direct/packed read follows the normal pass. */
        if(!replay_depth)timings[2]+=monotonic_ns()-export_start;
        uint64_t elapsed=monotonic_ns()-draw_start;
        timings[1]=elapsed>=timings[0]+timings[2]?elapsed-timings[0]-timings[2]:0;
    }
    if (gl_error != GL_NO_ERROR)
        snprintf(error, error_size, "OpenGL draw/readback failed (%#x)", gl_error);
    else
        snprintf(error, error_size, "%s", glGetString(GL_RENDERER));
    if (!restore_binding(previous)) {
        snprintf(error, error_size, "EGL restore presenter binding failed (%#x)", eglGetError());
        return 0;
    }
    return gl_error == GL_NO_ERROR ? (depth_failed ? 2 : 1) : 0;
}
