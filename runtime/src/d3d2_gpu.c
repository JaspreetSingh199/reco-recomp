#include <EGL/egl.h>
#include <EGL/eglext.h>
#include <GLES2/gl2.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <stdlib.h>
#include <time.h>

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
