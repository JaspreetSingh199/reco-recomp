static void evict_texture(struct gpu_target *t, struct cached_texture *e) {
    if (!e->name) return;
    glDeleteTextures(1,&e->name);
    if(e->alpha_name)glDeleteTextures(1,&e->alpha_name);
    t->texture_bytes -= e->bytes;
    t->evictions++;
    memset(e,0,sizeof(*e));
}
static struct cached_texture *texture_slot(struct gpu_target *t,uint64_t id) {
    size_t base=(id % (TEXTURE_CACHE_SLOTS/TEXTURE_CACHE_WAYS))*TEXTURE_CACHE_WAYS;
    struct cached_texture *victim=&t->textures[base];
    for(size_t i=0;i<TEXTURE_CACHE_WAYS;i++){
        struct cached_texture *e=&t->textures[base+i];
        if(e->id==id && e->name)return e;
        if(e->used<victim->used)victim=e;
    }
    return victim;
}
static uint64_t monotonic_ns(void) {
    struct timespec now;
    clock_gettime(CLOCK_MONOTONIC, &now);
    return (uint64_t)now.tv_sec * 1000000000 + now.tv_nsec;
}

/* Seed the existing GLES2 depth buffer from 16-bit guest samples without
 * modifying color. Pixel-center points need no new shader/GL extension.
 * Only nonuniform preservation uses this path; bounded batches avoid a
 * full-frame vertex allocation. Max-depth pixels already match the clear. */
static void seed_guest_depth(struct gpu_target *t, const uint16_t *depth,
                             int x0,int y0,int w,int h,const struct gpu_uniforms *u,int encode) {
    float positions[4096][4];
    size_t count=0;
    glColorMask(encode,encode,encode,encode);
    glEnable(GL_DEPTH_TEST);
    glDepthFunc(GL_ALWAYS);
    glDepthMask(GL_TRUE);
    glUniform1i(u->u_textured,0);
    glUniform1i(u->u_color_key,0);
    glUniform1i(u->u_alpha_test,0);
    glUniform1i(u->u_fog,0);
    glEnableVertexAttribArray(0);
    glDisableVertexAttribArray(1);
    glDisableVertexAttribArray(2);
    glDisableVertexAttribArray(3);
    glVertexAttrib4f(1,1.0f,1.0f,1.0f,1.0f);
    glVertexAttrib2f(2,0.0f,0.0f);
    glVertexAttrib1f(3,0.0f);
    glVertexAttribPointer(0,4,GL_FLOAT,GL_FALSE,0,positions);
    for (int y=y0;y<y0+h;y++) {
        for (int x=x0;x<x0+w;x++) {
            uint16_t z=depth[(size_t)y*(size_t)t->width+(size_t)x];
            if (z==UINT16_MAX) continue;
            positions[count][0]=(float)x+0.5f;
            positions[count][1]=(float)y+0.5f;
            positions[count][2]=(float)z/65535.0f;
            positions[count][3]=1.0f;
            if (++count==4096) {
                glDrawArrays(GL_POINTS,0,(GLsizei)count);
                count=0;
            }
        }
    }
    if (count) glDrawArrays(GL_POINTS,0,(GLsizei)count);
    glColorMask(GL_TRUE,GL_TRUE,GL_TRUE,GL_TRUE);
    /* The normal draw loop initializes every tracked state on first draw. */
}

/* Convert the guest's top-down rows to GL texture order, including
 * max-depth values. Upload only the requested clip, with no extra allocation
 * once the reusable depth pack buffer is large enough. */
static int seed_depth_texture(struct gpu_target *t,const uint16_t *depth,int x,int y,int w,int h){
    size_t count=(size_t)w*(size_t)h;
    if(count>SIZE_MAX/sizeof(uint16_t) ||
       !reserve_depth_scratch(t,count*sizeof(uint16_t)))return 0;
    uint16_t *rows=(uint16_t *)t->depth_pack_pixels;
    for(int row=0;row<h;row++)
        memcpy(rows+(size_t)row*(size_t)w,
               depth+(size_t)(y+h-1-row)*(size_t)t->width+(size_t)x,
               (size_t)w*sizeof(uint16_t));
    int ok=upload_depth_region(t,x,t->height-y-h,w,h,rows);
    glBindFramebuffer(GL_FRAMEBUFFER,t->depth_fbo);
    if(!ok){
        t->depth_upload_enabled=0;
        /* A failed optional upload must never leave partial seed values.
         * The active clip has already been set by the scene setup. */
        glDepthMask(GL_TRUE);glClearDepthf(1.0f);glClear(GL_DEPTH_BUFFER_BIT);
        fprintf(stderr,"D3D2_DEPTH_UPLOAD disabled: using point seed\n");
    }
    return ok;
}

/* If the EGL config has wider depth, provision exact D16 using a core
 * GLES2 renderbuffer. Both normal and encoding passes use the same FBO.
 * A driver that cannot supply D16/RGBA8 stays on its original color path. */
static int prepare_replay_fbo(struct gpu_target *t){
    if(!t->replay_requires_fbo || t->replay_fbo)return 1;
    glActiveTexture(GL_TEXTURE0);
    glGenTextures(1,&t->replay_color);glBindTexture(GL_TEXTURE_2D,t->replay_color);
    depth_texture_params();
    glTexImage2D(GL_TEXTURE_2D,0,GL_RGBA,t->width,t->height,0,GL_RGBA,GL_UNSIGNED_BYTE,NULL);
    glBindTexture(GL_TEXTURE_2D,0);
    glGenRenderbuffers(1,&t->replay_depth);glBindRenderbuffer(GL_RENDERBUFFER,t->replay_depth);
    glRenderbufferStorage(GL_RENDERBUFFER,GL_DEPTH_COMPONENT16,t->width,t->height);
    glBindRenderbuffer(GL_RENDERBUFFER,0);
    glGenFramebuffers(1,&t->replay_fbo);glBindFramebuffer(GL_FRAMEBUFFER,t->replay_fbo);
    glFramebufferTexture2D(GL_FRAMEBUFFER,GL_COLOR_ATTACHMENT0,GL_TEXTURE_2D,t->replay_color,0);
    glFramebufferRenderbuffer(GL_FRAMEBUFFER,GL_DEPTH_ATTACHMENT,GL_RENDERBUFFER,t->replay_depth);
    GLint bits=0,r=0,g=0,b=0,a=0,samples=0;
    glGetIntegerv(GL_DEPTH_BITS,&bits);glGetIntegerv(GL_RED_BITS,&r);
    glGetIntegerv(GL_GREEN_BITS,&g);glGetIntegerv(GL_BLUE_BITS,&b);glGetIntegerv(GL_ALPHA_BITS,&a);
    glGetIntegerv(GL_SAMPLE_BUFFERS,&samples);
    if(t->replay_color && t->replay_depth && t->replay_fbo &&
        glCheckFramebufferStatus(GL_FRAMEBUFFER)==GL_FRAMEBUFFER_COMPLETE &&
        bits==16 && r>=8 && g>=8 && b>=8 && a>=8 && !samples && glGetError()==GL_NO_ERROR)return 1;
    glBindFramebuffer(GL_FRAMEBUFFER,0);
    if(t->replay_fbo)glDeleteFramebuffers(1,&t->replay_fbo);
    if(t->replay_color)glDeleteTextures(1,&t->replay_color);
    if(t->replay_depth)glDeleteRenderbuffers(1,&t->replay_depth);
    t->replay_fbo=t->replay_color=t->replay_depth=0;
    for(int i=0;i<8 && glGetError()!=GL_NO_ERROR;i++){}
    return 0;
}
/* Probe actual raster depth equality and byte encoding, not just advertised
 * shader precision. Both exact seed values and fractional draw depths must
 * match D16 clear/compare semantics before enabling replay. */
static int probe_depth_replay(struct gpu_target *t){
    if(t->replay_probed)return t->replay_available;
    t->replay_probed=1;
    struct gpu_uniforms *u=&t->replay;
    if(!prepare_replay_fbo(t)){t->replay_available=0;return 0;}
    glBindFramebuffer(GL_FRAMEBUFFER,t->replay_fbo);
    glUseProgram(t->replay_program);
    glUniform2f(u->u_size,(float)t->width,(float)t->height);
    glUniform1i(u->u_textured,0);glUniform1i(u->u_color_key,0);glUniform1i(u->u_alpha_test,0);
    glViewport(0,0,t->width,t->height);
    glEnable(GL_SCISSOR_TEST);glScissor(0,t->height-1,1,1);
    glEnable(GL_DEPTH_TEST);glDepthMask(GL_TRUE);glDepthFunc(GL_EQUAL);
    glDisable(GL_CULL_FACE);glDisable(GL_BLEND);
    GLboolean dither=glIsEnabled(GL_DITHER);glDisable(GL_DITHER);
    glColorMask(GL_TRUE,GL_TRUE,GL_TRUE,GL_TRUE);
    glEnableVertexAttribArray(0);glDisableVertexAttribArray(1);
    glDisableVertexAttribArray(2);glDisableVertexAttribArray(3);
    glVertexAttrib4f(1,1,1,1,1);glVertexAttrib2f(2,0,0);glVertexAttrib1f(3,0);
    static const uint16_t expected[]={0,1,255,256,16384,32768,32769,65534,65535};
    int ok=1;
    for(size_t i=0;i<sizeof(expected)/sizeof(expected[0]);i++){
        uint8_t pixel[4]={0};
        float point[]={0.5f,0.5f,(float)expected[i]/65535.0f,1.0f};
        if(i==4)point[2]=0.25f;
        if(i==5)point[2]=0.5f;
        glClearDepthf((float)expected[i]/65535.0f);
        glClearColor(0,0,0,0);glClear(GL_COLOR_BUFFER_BIT|GL_DEPTH_BUFFER_BIT);
        glVertexAttribPointer(0,4,GL_FLOAT,GL_FALSE,0,point);
        glDrawArrays(GL_POINTS,0,1);
        glReadPixels(0,t->height-1,1,1,GL_RGBA,GL_UNSIGNED_BYTE,pixel);
        if(pixel[3]!=255 || ((uint16_t)pixel[0]|((uint16_t)pixel[1]<<8))!=expected[i] ||
            glGetError()!=GL_NO_ERROR){ok=0;break;}
    }
    glDisable(GL_SCISSOR_TEST);
    if(dither)glEnable(GL_DITHER);
    if(!ok){for(int i=0;i<8 && glGetError()!=GL_NO_ERROR;i++){}t->replay_available=0;}
    return ok;
}
static void clear_encoded_depth(float depth){
    if(!(depth>0.0f))depth=0.0f;else if(depth>1.0f)depth=1.0f;
    unsigned int z=(unsigned int)(depth*65535.0f+0.5f);
    if(z>65535u)z=65535u;
    glColorMask(GL_TRUE,GL_TRUE,GL_TRUE,GL_TRUE);
    glClearColor((z&255u)/255.0f,(z>>8)/255.0f,0,1);
}

