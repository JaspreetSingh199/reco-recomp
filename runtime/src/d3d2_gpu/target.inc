
struct gpu_vertex { float x, y, z, rhw; uint8_t r, g, b, a; float u, v, fog_factor; };

static GLuint shader(GLenum type, const char *source) {
    GLuint result = glCreateShader(type);
    GLint success = 0;
    glShaderSource(result, 1, &source, NULL);
    glCompileShader(result);
    glGetShaderiv(result, GL_COMPILE_STATUS, &success);
    if (!success) { glDeleteShader(result); return 0; }
    return result;
}

struct gpu_state { int depth, depth_write, depth_func, blend, src_blend, dst_blend, min_filter, mag_filter, cull; int alpha_test, alpha_func, alpha_ref, fog; uint32_t fog_color; int address_u, address_v, color_key, texture_blend, dither; };
struct gpu_draw { const struct gpu_vertex *vertices; size_t count; const uint16_t *indices; size_t index_count; int topology; const uint8_t *texture; int tex_width, tex_height; uint64_t texture_id; struct gpu_state state; int clip[4]; uint32_t clear_flags, clear_color; };

/* Cache upload objects belonging to immutable Rust texture snapshots. */
#define TEXTURE_CACHE_SLOTS 512
#define TEXTURE_CACHE_WAYS 8
#define TEXTURE_CACHE_BUDGET (64u * 1024u * 1024u)
struct cached_texture { uint64_t id, used; size_t bytes; GLuint name, alpha_name; int min_filter, mag_filter, address_u, address_v; };


struct gpu_uniforms { GLint u_size, u_color_key, u_texture_blend, u_alpha_test, u_alpha_func, u_alpha_ref, u_fog, u_fog_color, u_textured, u_tex, u_material_alpha; };
struct gpu_target {
    EGLDisplay display;
    EGLContext context;
    EGLSurface surface;
    GLuint program, replay_program;
    struct gpu_uniforms normal, replay;
    int replay_available, replay_probed, replay_requires_fbo;
    GLuint replay_fbo,replay_color,replay_depth;
    int width, height, depth_read_mode; /* 0: none, 1: NV direct, 2: OES depth texture, 3: exact D16 replay */
    int depth_pack_fallback;
    GLuint depth_fbo, depth_texture, depth_color, depth_pack_program;
    GLint depth_pack_size, depth_pack_sampler;
    uint8_t *depth_pack_pixels;
    size_t depth_pack_capacity;
    int depth_upload_enabled;
    struct cached_texture textures[TEXTURE_CACHE_SLOTS];
    uint64_t clock, hits, uploads, transient_uploads, evictions, scenes;
    size_t texture_bytes;
};
static GLuint variant_shader(GLenum type,const char *source,const char *prefix) {
    GLuint result=glCreateShader(type);
    GLint success=0;
    const char *parts[]={prefix,source};
    glShaderSource(result,2,parts,NULL);
    glCompileShader(result);
    glGetShaderiv(result,GL_COMPILE_STATUS,&success);
    if(!success){glDeleteShader(result);return 0;}
    return result;
}
static void get_uniforms(GLuint program,struct gpu_uniforms *u) {
    u->u_size=glGetUniformLocation(program,"size");
    u->u_color_key=glGetUniformLocation(program,"color_key");
    u->u_texture_blend=glGetUniformLocation(program,"texture_blend");
    u->u_alpha_test=glGetUniformLocation(program,"alpha_test");
    u->u_alpha_func=glGetUniformLocation(program,"alpha_func");
    u->u_alpha_ref=glGetUniformLocation(program,"alpha_ref");
    u->u_fog=glGetUniformLocation(program,"fog");
    u->u_fog_color=glGetUniformLocation(program,"fog_color");
    u->u_textured=glGetUniformLocation(program,"textured");
    u->u_tex=glGetUniformLocation(program,"tex");
    u->u_material_alpha=glGetUniformLocation(program,"material_alpha");
    glUseProgram(program);
    glUniform1i(u->u_tex,0);
    glUniform1i(u->u_material_alpha,1);
}
static GLuint link_replay_program(const char *vs,const char *fs,struct gpu_uniforms *u) {
    GLuint v=shader(GL_VERTEX_SHADER,vs),f=variant_shader(GL_FRAGMENT_SHADER,fs,"#define RECOIL_DEPTH_REPLAY 1\n");
    if(!v || !f){if(v)glDeleteShader(v);if(f)glDeleteShader(f);return 0;}
    GLuint p=glCreateProgram();
    glAttachShader(p,v);glAttachShader(p,f);
    glBindAttribLocation(p,0,"p");glBindAttribLocation(p,1,"color");
    glBindAttribLocation(p,2,"uv");glBindAttribLocation(p,3,"fog_factor");glLinkProgram(p);
    glDeleteShader(v);glDeleteShader(f);
    GLint linked=0;glGetProgramiv(p,GL_LINK_STATUS,&linked);
    if(!linked){glDeleteProgram(p);return 0;}
    get_uniforms(p,u);
    return p;
}
/* SDL may leave a context current on the same host thread. Preserve its
 * binding across offscreen rendering, including when the client APIs differ. */
struct egl_binding {
    EGLDisplay display;
    EGLContext context;
    EGLSurface draw, read;
    EGLenum api;
};

static struct egl_binding current_binding(void) {
    return (struct egl_binding){
        eglGetCurrentDisplay(), eglGetCurrentContext(),
        eglGetCurrentSurface(EGL_DRAW), eglGetCurrentSurface(EGL_READ), eglQueryAPI()
    };
}

static EGLBoolean restore_binding(struct egl_binding previous) {
    if (eglGetCurrentContext() != EGL_NO_CONTEXT &&
        !eglMakeCurrent(eglGetCurrentDisplay(), EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT))
        return EGL_FALSE;
    if (!eglBindAPI(previous.api))
        return EGL_FALSE;
    return previous.context == EGL_NO_CONTEXT ||
        eglMakeCurrent(previous.display, previous.draw, previous.read, previous.context);
}

static void destroy_target(struct gpu_target *t) {
    if (!t) return;
    if (t->context != EGL_NO_CONTEXT) {
        if (eglGetCurrentContext() == t->context)
            eglMakeCurrent(t->display, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
        eglDestroyContext(t->display,t->context);
    }
    if (t->surface != EGL_NO_SURFACE) eglDestroySurface(t->display,t->surface);
    /* The EGL display is shared. Target teardown owns only its context and pbuffer. */
    free(t->depth_pack_pixels);
    free(t);
}
void recoil_d3d2_target_destroy(struct gpu_target *t) { destroy_target(t); }
/* Match whole extension tokens, not driver-specific extension prefixes. */
static int has_extension(const char *extensions, const char *name) {
    if (!extensions) return 0;
    size_t len = strlen(name);
    const char *p = extensions;
    while ((p = strstr(p,name))) {
        if ((p == extensions || p[-1] == ' ') && (p[len] == ' ' || p[len] == '\0')) return 1;
        p += len;
    }
    return 0;
}
int recoil_d3d2_target_can_read_depth16(const struct gpu_target *t) { return t->depth_read_mode!=0; }

static int reserve_depth_scratch(struct gpu_target *t,size_t bytes){
    if(bytes>t->depth_pack_capacity){
        uint8_t *p=realloc(t->depth_pack_pixels,bytes);
        if(!p)return 0;
        t->depth_pack_pixels=p;t->depth_pack_capacity=bytes;
    }
    return 1;
}
/* OES_depth_texture permits ushort subimage uploads. Do not bind the
 * source depth texture while its framebuffer is active. */
static int upload_depth_region(struct gpu_target *t,int x,int gl_y,int w,int h,const uint16_t *data){
    glBindFramebuffer(GL_FRAMEBUFFER,0);
    glActiveTexture(GL_TEXTURE0);glBindTexture(GL_TEXTURE_2D,t->depth_texture);
    glPixelStorei(GL_UNPACK_ALIGNMENT,1);
    glTexSubImage2D(GL_TEXTURE_2D,0,x,gl_y,w,h,GL_DEPTH_COMPONENT,GL_UNSIGNED_SHORT,data);
    glPixelStorei(GL_UNPACK_ALIGNMENT,4);
    glBindTexture(GL_TEXTURE_2D,0);
    GLenum err=glGetError();
    if(err!=GL_NO_ERROR){
        for(int i=0;i<8 && glGetError()!=GL_NO_ERROR;i++){}
        return 0;
    }
    return 1;
}

/* OES_depth_texture allows an ordinary sampler to read normalized depth.
 * Render depth into two RGB8 channels in the pbuffer AFTER the normal
 * scene color readback. The source depth texture is no longer attached
 * to the current framebuffer, so there is no texture feedback loop.
 * Only requested depth export uses this path. */
static int pack_depth_region(struct gpu_target *t,int x,int gl_y,int w,int h,uint16_t *out) {
    size_t count=(size_t)w*(size_t)h;
    if (count>SIZE_MAX/4) return 0;
    if(!reserve_depth_scratch(t,count*4))return 0;
    static const GLfloat quad[]={-1,-1,1,-1,-1,1,1,1};
    glBindFramebuffer(GL_FRAMEBUFFER,0);
    glViewport(0,0,t->width,t->height);
    glEnable(GL_SCISSOR_TEST);glScissor(x,gl_y,w,h);
    glDisable(GL_DEPTH_TEST);glDepthMask(GL_FALSE);
    GLboolean dither=glIsEnabled(GL_DITHER);
    glDisable(GL_BLEND);glDisable(GL_DITHER);glDisable(GL_CULL_FACE);
    glColorMask(GL_TRUE,GL_TRUE,GL_TRUE,GL_TRUE);
    glUseProgram(t->depth_pack_program);
    glUniform2f(t->depth_pack_size,(GLfloat)t->width,(GLfloat)t->height);
    glUniform1i(t->depth_pack_sampler,0);
    glActiveTexture(GL_TEXTURE0);
    glBindTexture(GL_TEXTURE_2D,t->depth_texture);
    glEnableVertexAttribArray(0);
    glDisableVertexAttribArray(1);glDisableVertexAttribArray(2);glDisableVertexAttribArray(3);
    glVertexAttribPointer(0,2,GL_FLOAT,GL_FALSE,0,quad);
    glDrawArrays(GL_TRIANGLE_STRIP,0,4);
    glReadPixels(x,gl_y,w,h,GL_RGBA,GL_UNSIGNED_BYTE,t->depth_pack_pixels);
    glBindTexture(GL_TEXTURE_2D,0);
    glDisable(GL_SCISSOR_TEST);glDepthMask(GL_TRUE);
    // Depth bytes require no dithering, but do not change the normal
    // scene's color policy, including on probe or readback failure.
    if(dither)glEnable(GL_DITHER);
    if(glGetError()!=GL_NO_ERROR)return 0;
    for(size_t i=0;i<count;i++)
        out[i]=(uint16_t)((uint16_t)t->depth_pack_pixels[i*4]|((uint16_t)t->depth_pack_pixels[i*4+1]<<8));
    return 1;
}
static void drop_depth_pack(struct gpu_target *t){
    glBindFramebuffer(GL_FRAMEBUFFER,0);
    glActiveTexture(GL_TEXTURE0);glBindTexture(GL_TEXTURE_2D,0);
    if(t->depth_fbo)glDeleteFramebuffers(1,&t->depth_fbo);
    if(t->depth_texture)glDeleteTextures(1,&t->depth_texture);
    if(t->depth_color)glDeleteTextures(1,&t->depth_color);
    if(t->depth_pack_program)glDeleteProgram(t->depth_pack_program);
    t->depth_fbo=t->depth_texture=t->depth_color=t->depth_pack_program=0;
    t->depth_upload_enabled=0;
    free(t->depth_pack_pixels);t->depth_pack_pixels=NULL;t->depth_pack_capacity=0;
    /* Drain errors from this optional path, not the main scene. */
    for(int i=0;i<8 && glGetError()!=GL_NO_ERROR;i++){}
}
static void depth_texture_params(void){
    glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MIN_FILTER,GL_NEAREST);
    glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MAG_FILTER,GL_NEAREST);
    glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_WRAP_S,GL_CLAMP_TO_EDGE);
    glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_WRAP_T,GL_CLAMP_TO_EDGE);
}
static int prepare_depth_pack(struct gpu_target *t){
    if(t->depth_fbo)return 1;
    /* Lazy allocation: no extra full-size FBO for frames without an
     * attached guest Z16 surface or without arbitrary depth writes. */
    static const char *vs="attribute vec2 p; void main(){gl_Position=vec4(p,0.0,1.0);}";
    static const char *fs="precision highp float; uniform highp sampler2D depth_tex; uniform highp vec2 size;"
        "void main(){highp float z=floor(clamp(texture2D(depth_tex,gl_FragCoord.xy/size).r,0.0,1.0)*65535.0+0.5);"
        "highp float hi=floor(z/256.0); gl_FragColor=vec4((z-hi*256.0)/255.0,hi/255.0,0.0,1.0);}";
    GLuint v=shader(GL_VERTEX_SHADER,vs),f=shader(GL_FRAGMENT_SHADER,fs);
    if(!v || !f){
        if(v)glDeleteShader(v);
        if(f)glDeleteShader(f);
        drop_depth_pack(t);
        return 0;
    }
    t->depth_pack_program=glCreateProgram();
    glAttachShader(t->depth_pack_program,v);glAttachShader(t->depth_pack_program,f);
    glBindAttribLocation(t->depth_pack_program,0,"p");glLinkProgram(t->depth_pack_program);
    glDeleteShader(v);glDeleteShader(f);
    GLint linked=0;glGetProgramiv(t->depth_pack_program,GL_LINK_STATUS,&linked);
    if(!linked)goto failed;
    t->depth_pack_size=glGetUniformLocation(t->depth_pack_program,"size");
    t->depth_pack_sampler=glGetUniformLocation(t->depth_pack_program,"depth_tex");
    glActiveTexture(GL_TEXTURE0);
    glGenTextures(1,&t->depth_color);glBindTexture(GL_TEXTURE_2D,t->depth_color);
    depth_texture_params();
    glTexImage2D(GL_TEXTURE_2D,0,GL_RGBA,t->width,t->height,0,GL_RGBA,GL_UNSIGNED_BYTE,NULL);
    glGenTextures(1,&t->depth_texture);glBindTexture(GL_TEXTURE_2D,t->depth_texture);
    depth_texture_params();
    glTexImage2D(GL_TEXTURE_2D,0,GL_DEPTH_COMPONENT,t->width,t->height,0,GL_DEPTH_COMPONENT,GL_UNSIGNED_SHORT,NULL);
    glBindTexture(GL_TEXTURE_2D,0);
    glGenFramebuffers(1,&t->depth_fbo);glBindFramebuffer(GL_FRAMEBUFFER,t->depth_fbo);
    glFramebufferTexture2D(GL_FRAMEBUFFER,GL_COLOR_ATTACHMENT0,GL_TEXTURE_2D,t->depth_color,0);
    glFramebufferTexture2D(GL_FRAMEBUFFER,GL_DEPTH_ATTACHMENT,GL_TEXTURE_2D,t->depth_texture,0);
    if(glCheckFramebufferStatus(GL_FRAMEBUFFER)!=GL_FRAMEBUFFER_COMPLETE)goto failed;
    GLint bits=0,r=0,g=0,b=0,a=0,samples=0;
    glGetIntegerv(GL_DEPTH_BITS,&bits);glGetIntegerv(GL_RED_BITS,&r);
    glGetIntegerv(GL_GREEN_BITS,&g);glGetIntegerv(GL_BLUE_BITS,&b);glGetIntegerv(GL_ALPHA_BITS,&a);
    glGetIntegerv(GL_SAMPLE_BUFFERS,&samples);
    if(bits!=16 || r<8 || g<8 || b<8 || a<8 || samples!=0 || glGetError()!=GL_NO_ERROR)goto failed;
    /* Check driver precision, texture sample semantics and byte packing
     * once before enabling the FBO for guest color/depth. Exercise low,
     * high, carry-boundary and endpoint values. */
    static const uint16_t probes[]={0,1,255,256,32769,65534,65535};
    for(size_t i=0;i<sizeof(probes)/sizeof(probes[0]);i++){
        uint16_t got=0;
        glBindFramebuffer(GL_FRAMEBUFFER,t->depth_fbo);
        glEnable(GL_SCISSOR_TEST);glScissor(0,0,1,1);
        glDepthMask(GL_TRUE);glClearDepthf((GLfloat)probes[i]/65535.0f);
        glClear(GL_DEPTH_BUFFER_BIT);
        if(!pack_depth_region(t,0,0,1,1,&got) || got!=probes[i])goto failed;
    }
    /* Verify actual upload conversion too; an implementation may render
     * exact clears but reject CPU depth uploads or quantize their values.
     * This opt-out also permits direct A/B comparison with point seeding. */
    const char *upload=getenv("RECOIL_D3D2_DEPTH_UPLOAD");
    t->depth_upload_enabled=!(upload && strcmp(upload,"0")==0);
    for(size_t i=0;t->depth_upload_enabled && i<sizeof(probes)/sizeof(probes[0]);i++){
        uint16_t got=0;
        if(!upload_depth_region(t,0,0,1,1,&probes[i]) ||
           !pack_depth_region(t,0,0,1,1,&got) || got!=probes[i]){
            t->depth_upload_enabled=0;
            fprintf(stderr,"D3D2_DEPTH_UPLOAD unavailable: using point seed\n");
        }
    }
    return 1;
failed:
    drop_depth_pack(t);
    return 0;
}
struct gpu_target *recoil_d3d2_target_create(int width, int height, char *error, size_t error_size) {
    struct gpu_target *t = calloc(1,sizeof(*t));
    if (!t) { snprintf(error,error_size,"target allocation failed"); return NULL; }
    struct egl_binding previous = current_binding();
    EGLDisplay display = EGL_NO_DISPLAY;
    EGLContext context = EGL_NO_CONTEXT;
    EGLSurface surface = EGL_NO_SURFACE;
    GLuint vertex_shader = 0, fragment_shader = 0, program = 0;
    EGLint n = 0;
    const EGLint config_attrs[] = {EGL_SURFACE_TYPE,EGL_PBUFFER_BIT,EGL_RENDERABLE_TYPE,EGL_OPENGL_ES2_BIT,
        EGL_RED_SIZE,8,EGL_GREEN_SIZE,8,EGL_BLUE_SIZE,8,EGL_ALPHA_SIZE,8,EGL_DEPTH_SIZE,16,EGL_NONE};
    const EGLint surface_attrs[] = {EGL_WIDTH,width,EGL_HEIGHT,height,EGL_NONE};
    const EGLint context_attrs[] = {EGL_CONTEXT_CLIENT_VERSION,2,EGL_NONE};
    EGLConfig config;
    PFNEGLGETPLATFORMDISPLAYEXTPROC platform = (PFNEGLGETPLATFORMDISPLAYEXTPROC)eglGetProcAddress("eglGetPlatformDisplayEXT");
    if (!platform) { snprintf(error,error_size,"EGL surfaceless platform unavailable"); goto done; }
    display = platform(EGL_PLATFORM_SURFACELESS_MESA, EGL_DEFAULT_DISPLAY, NULL);
    if (previous.context != EGL_NO_CONTEXT &&
        !eglMakeCurrent(previous.display, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT)) {
        snprintf(error, error_size, "EGL release presenter binding failed (%#x)", eglGetError());
        free(t);
        return NULL;
    }
    if (display == EGL_NO_DISPLAY || !eglInitialize(display, NULL, NULL) ||
        !eglBindAPI(EGL_OPENGL_ES_API) || !eglChooseConfig(display,config_attrs,&config,1,&n) || n != 1) {
        snprintf(error,error_size,"EGL initialization failed (%#x)",eglGetError()); goto done;
    }
    surface = eglCreatePbufferSurface(display, config, surface_attrs);
    if (surface == EGL_NO_SURFACE) {
        snprintf(error, error_size, "eglCreatePbufferSurface failed (%#x)", eglGetError());
        goto done;
    }
    context = eglCreateContext(display, config, EGL_NO_CONTEXT, context_attrs);
    if (context == EGL_NO_CONTEXT) {
        snprintf(error, error_size, "eglCreateContext failed (%#x)", eglGetError());
        goto done;
    }
    if (!eglMakeCurrent(display, surface, surface, context)) {
        snprintf(error, error_size, "eglMakeCurrent for new target failed (%#x)", eglGetError());
        goto done;
    }
    const char *vs = "attribute vec4 p; attribute vec4 color; attribute vec2 uv; attribute float fog_factor; varying mediump float fog_amount; varying mediump vec2 texcoord; varying mediump vec4 c; uniform vec2 size;"
                     "void main(){ gl_PointSize=1.0; float w=1.0/p.w; gl_Position=vec4((p.x*2.0/size.x-1.0)*w,"
                     "(1.0-p.y*2.0/size.y)*w,(p.z*2.0-1.0)*w,w); c=color; texcoord=uv; fog_amount=fog_factor; }";
    const char *fs = "precision mediump float; varying mediump vec4 c; varying mediump vec2 texcoord; varying mediump float fog_amount;"
        "uniform sampler2D tex; uniform sampler2D material_alpha; uniform bool textured; uniform int texture_blend; uniform int color_key; uniform bool alpha_test; uniform int alpha_func;"
        "uniform float alpha_ref; uniform bool fog; uniform vec3 fog_color;"
        "bool pass_alpha(float a){ float v=floor(a*255.0+0.5);"
        "if(alpha_func==1)return false; if(alpha_func==2)return v<alpha_ref;"
        "if(alpha_func==3)return v==alpha_ref; if(alpha_func==4)return v<=alpha_ref;"
        "if(alpha_func==5)return v>alpha_ref; if(alpha_func==6)return v!=alpha_ref;"
        "if(alpha_func==7)return v>=alpha_ref; return true; }"
        "void main(){ vec4 sample_color=textured ? texture2D(tex,texcoord) : vec4(1.0); if(textured && color_key!=0){ if(sample_color.a==0.0)discard; if(color_key==2){sample_color.a=sample_color.a>0.5?1.0:0.0;} else {float coverage=sample_color.a; sample_color.rgb=clamp(sample_color.rgb/coverage,0.0,1.0); if(color_key>=3)sample_color.a=texture2D(material_alpha,texcoord).a;} } vec4 p=c*sample_color; if(textured){ if(texture_blend==1 || texture_blend==8) p=sample_color; else if(texture_blend==2) p=vec4(c.rgb*sample_color.rgb,c.a); else if(texture_blend==9) p=vec4(c.rgb*sample_color.rgb,sample_color.a); else if(texture_blend==3) p=vec4(mix(c.rgb,sample_color.rgb,sample_color.a),c.a); else if(texture_blend==7) p=vec4(min(c.rgb+sample_color.rgb,vec3(1.0)),c.a); }"
        "if(alpha_test && !pass_alpha(p.a))discard;"
        "\n#ifdef RECOIL_DEPTH_REPLAY\n"
        "highp float z=gl_FragCoord.z; z=floor(clamp(z,0.0,1.0)*65535.0+0.5);"
        "highp float hi=floor(z/256.0); gl_FragColor=vec4((z-hi*256.0)/255.0,hi/255.0,0.0,1.0);"
        "\n#else\n"
        "if(fog)p.rgb=mix(fog_color,p.rgb,clamp(fog_amount,0.0,1.0)); gl_FragColor=p;"
        "\n#endif\n}";
    vertex_shader=shader(GL_VERTEX_SHADER,vs); fragment_shader=shader(GL_FRAGMENT_SHADER,fs);
    if (!vertex_shader || !fragment_shader) { snprintf(error,error_size,"shader compilation failed"); goto done; }
    program=glCreateProgram(); glAttachShader(program,vertex_shader); glAttachShader(program,fragment_shader);
    glBindAttribLocation(program,0,"p"); glBindAttribLocation(program,1,"color"); glBindAttribLocation(program,2,"uv"); glBindAttribLocation(program,3,"fog_factor"); glLinkProgram(program);
    GLint linked=0; glGetProgramiv(program,GL_LINK_STATUS,&linked);
    if (!linked) { snprintf(error,error_size,"shader linking failed"); goto done; }
    glDeleteShader(vertex_shader); glDeleteShader(fragment_shader);
    t->display=display; t->context=context; t->surface=surface; t->program=program;
    t->width=width; t->height=height;
    GLint depth_bits=0, sample_buffers=0;
    glGetIntegerv(GL_DEPTH_BITS,&depth_bits);
    glGetIntegerv(GL_SAMPLE_BUFFERS,&sample_buffers);
    const char *extensions=(const char *)glGetString(GL_EXTENSIONS);
    int direct=depth_bits==16 && sample_buffers==0 && has_extension(extensions,"GL_NV_read_depth");
    GLint range[2]={0,0},precision=0,r=0,g=0,b=0,a=0;
    glGetShaderPrecisionFormat(GL_FRAGMENT_SHADER,GL_HIGH_FLOAT,range,&precision);
    glGetIntegerv(GL_RED_BITS,&r);glGetIntegerv(GL_GREEN_BITS,&g);
    glGetIntegerv(GL_BLUE_BITS,&b);glGetIntegerv(GL_ALPHA_BITS,&a);
    int packed=sample_buffers==0 && r>=8 && g>=8 && b>=8 && a>=8 &&
        precision>=23 && range[1]>=16 && has_extension(extensions,"GL_OES_depth_texture");
    const char *force_pack=getenv("RECOIL_D3D2_DEPTH_PACK");
    if(force_pack && !strcmp(force_pack,"0"))packed=0;
    /* Exact depth replay needs no depth texture or read-depth extension.
     * It is selected only for non-MSAA D16 + RGBA8 with highp fragments.
     * Separate shader means normal submissions retain the original shader. */
    const char *force_replay=getenv("RECOIL_D3D2_DEPTH_REPLAY");
    t->replay_requires_fbo=depth_bits!=16;
    int replay=sample_buffers==0 && r>=8 && g>=8 && b>=8 && a>=8 &&
        precision>=23 && range[1]>=16 && !(force_replay && !strcmp(force_replay,"0"));
    if(replay){
        t->replay_program=link_replay_program(vs,fs,&t->replay);
        t->replay_available=t->replay_program!=0;
        if(!t->replay_available)for(int i=0;i<8 && glGetError()!=GL_NO_ERROR;i++){}
    }
    t->depth_read_mode=force_replay && !strcmp(force_replay,"1") ? (t->replay_available ? 3 : 0) :
        (force_pack && !strcmp(force_pack,"1") ? (packed ? 2 : 0) :
        (direct ? 1 : (packed ? 2 : (t->replay_available ? 3 : 0))));
    t->depth_pack_fallback=t->depth_read_mode==1 && packed;
    /* Forced pack is a distinct diagnostic; never disguise its failure. */
    if(force_pack && !strcmp(force_pack,"1") && !(force_replay && !strcmp(force_replay,"1")))
        t->replay_available=0;
    get_uniforms(program,&t->normal);
    if (!restore_binding(previous)) {
        snprintf(error, error_size, "EGL restore presenter binding failed (%#x)", eglGetError());
        goto done;
    }
    return t;
done:
    restore_binding(previous);
    t->display=display; t->context=context; t->surface=surface;
    destroy_target(t);
    return NULL;
}
