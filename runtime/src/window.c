/* SDL is used only to present the guest's software pixels and collect input. */
#include <SDL.h>

static SDL_Window *window;
static SDL_Renderer *renderer;
static SDL_Texture *texture;
static int frame_width, frame_height;
static int direct_surface;

/* Fit and inverse mapping must use the exact same integer viewport. */
static int aspect_fit(int width,int height,int fw,int fh,SDL_Rect *rect) {
    if (width<=0 || height<=0 || fw<=0 || fh<=0) return 0;
    int w=width,h=height;
    if ((long long)w*fh>(long long)h*fw) w=(int)((long long)h*fw/fh);
    else h=(int)((long long)w*fh/fw);
    if (w<=0 || h<=0) return 0;
    *rect=(SDL_Rect){(width-w)/2,(height-h)/2,w,h};
    return 1;
}

/* Pure mapping shared with Rust regression tests. Coordinates are in window
 * units; the surface can have a different pixel size on a high-DPI output. */
int recoil_window_map_coords(int *x,int *y,int ww,int wh,int sw,int sh,int fw,int fh) {
    SDL_Rect rect;
    if (ww<=0 || wh<=0 || *x<0 || *y<0 || *x>=ww || *y>=wh ||
        !aspect_fit(sw,sh,fw,fh,&rect)) return 0;
    int sx=(int)((long long)*x*sw/ww), sy=(int)((long long)*y*sh/wh);
    if (sx<rect.x || sy<rect.y || sx>=rect.x+rect.w || sy>=rect.y+rect.h) return 0;
    *x=(int)((long long)(sx-rect.x)*fw/rect.w);
    *y=(int)((long long)(sy-rect.y)*fh/rect.h);
    return 1;
}

void recoil_window_close(void) {
    SDL_DestroyTexture(texture);
    SDL_DestroyRenderer(renderer);
    SDL_DestroyWindow(window);
    texture = NULL;
    renderer = NULL;
    window = NULL;
    SDL_QuitSubSystem(SDL_INIT_VIDEO);
}

int recoil_window_open(int fullscreen) {
    if (SDL_Init(SDL_INIT_VIDEO) < 0)
        return -1;
    const int hardware = SDL_getenv("RECOIL_D3D2") != NULL;
    /* SDL's accelerated X11 framebuffer can leave a GLX context current.
     * That binding prevents the offscreen EGL renderer from becoming current. */
    if (hardware && SDL_strcmp(SDL_GetCurrentVideoDriver(), "x11") == 0)
        SDL_SetHintWithPriority(SDL_HINT_FRAMEBUFFER_ACCELERATION, "0", SDL_HINT_OVERRIDE);
    const char *width_env = SDL_getenv("RECOIL_WINDOW_WIDTH");
    const char *height_env = SDL_getenv("RECOIL_WINDOW_HEIGHT");
    int width = width_env ? SDL_atoi(width_env) : 640;
    int height = height_env ? SDL_atoi(height_env) : 480;
    if (width < 320 || width > 7680) width = 640;
    if (height < 240 || height > 4320) height = 480;
    window = SDL_CreateWindow("Recoil", SDL_WINDOWPOS_CENTERED, SDL_WINDOWPOS_CENTERED,
                              width, height, SDL_WINDOW_RESIZABLE |
                              (fullscreen ? SDL_WINDOW_FULLSCREEN_DESKTOP : 0));
    if (!window)
        return -1;
    direct_surface = hardware && SDL_getenv("RECOIL_SDL_RENDERER") == NULL;
    if (direct_surface) return SDL_GetWindowSurface(window) ? 0 : -1;
    /* Relative DirectInput steering uses device deltas, not logical frame
     * pixels. SDL still transforms absolute renderer events for menus. */
    SDL_SetHint("SDL_MOUSE_RELATIVE_SCALING", "0");
    renderer = SDL_CreateRenderer(window, -1, SDL_RENDERER_SOFTWARE);
    return renderer ? 0 : -1;
}

const char *recoil_window_error(void) {
    return SDL_GetError();
}

int recoil_window_present(const void *pixels, int width, int height) {
    if (direct_surface) {
        SDL_Surface *dst = SDL_GetWindowSurface(window);
        if (!dst) return -1;
        /* Exact-format, unscaled frames need no transient SDL surface or
         * blitter. Respect the real SDL pitch and lock requirements. */
        if (dst->w == width && dst->h == height &&
            dst->format->format == SDL_PIXELFORMAT_BGRA32 && dst->pitch >= width*4) {
            if (SDL_LockSurface(dst) < 0) return -1;
            for (int y=0;y<height;y++)
                SDL_memcpy((Uint8 *)dst->pixels+(size_t)y*dst->pitch,
                           (const Uint8 *)pixels+(size_t)y*width*4,(size_t)width*4);
            SDL_UnlockSurface(dst);
            return SDL_UpdateWindowSurface(window);
        }
        SDL_Surface *src = SDL_CreateRGBSurfaceWithFormatFrom((void *)pixels,width,height,32,width*4,SDL_PIXELFORMAT_BGRA32);
        if (!src) return -1;
        SDL_SetSurfaceBlendMode(src,SDL_BLENDMODE_NONE);
        SDL_Rect rect;
        if (!aspect_fit(dst->w,dst->h,width,height,&rect)) {
            SDL_FreeSurface(src);
            return SDL_SetError("Invalid presentation viewport");
        }
        int rc = 0;
        if (rect.w != dst->w || rect.h != dst->h)
            rc = SDL_FillRect(dst, NULL, 0);
        if (!rc)
            rc = rect.w == width && rect.h == height ? SDL_BlitSurface(src, NULL, dst, &rect)
                                         : SDL_BlitScaled(src, NULL, dst, &rect);
        SDL_FreeSurface(src);
        return rc<0 ? rc : SDL_UpdateWindowSurface(window);
    }
    if (!texture || width != frame_width || height != frame_height) {
        SDL_DestroyTexture(texture);
        texture = SDL_CreateTexture(renderer, SDL_PIXELFORMAT_BGRA32,
                                    SDL_TEXTUREACCESS_STREAMING, width, height);
        if (!texture || SDL_RenderSetLogicalSize(renderer, width, height) < 0)
            return -1;
        if (SDL_SetTextureBlendMode(texture, SDL_BLENDMODE_NONE) < 0) return -1;
        frame_width = width;
        frame_height = height;
    }
    if (SDL_UpdateTexture(texture, NULL, pixels, width * 4) < 0 ||
        SDL_RenderClear(renderer) < 0 || SDL_RenderCopy(renderer, texture, NULL, NULL) < 0)
        return -1;
    SDL_RenderPresent(renderer);
    return 0;
}

void recoil_window_capture(int capture) {
    SDL_SetRelativeMouseMode(capture ? SDL_TRUE : SDL_FALSE);
}

int recoil_window_fullscreen(void) {
    return SDL_SetWindowFullscreen(window, SDL_GetWindowFlags(window) & SDL_WINDOW_FULLSCREEN
                                          ? 0 : SDL_WINDOW_FULLSCREEN_DESKTOP);
}

/* Apply only host window geometry. Guest logical surface size is unchanged. */
int recoil_window_apply_display(int fullscreen, int width, int height) {
    if (!window || width < 320 || width > 7680 || height < 240 || height > 4320)
        return SDL_SetError("Invalid host window geometry");
    const int current = (SDL_GetWindowFlags(window) & SDL_WINDOW_FULLSCREEN) != 0;
    if (!fullscreen || !current) {
        if (current && SDL_SetWindowFullscreen(window, 0) < 0) return -1;
        SDL_SetWindowSize(window, width, height);
    }
    if (fullscreen && !current)
        return SDL_SetWindowFullscreen(window, SDL_WINDOW_FULLSCREEN_DESKTOP);
    return 0;
}

int recoil_window_poll(int out[5]) {
    SDL_Event event;
    while (SDL_PollEvent(&event)) {
        switch (event.type) {
        case SDL_QUIT:
            return 1;
        case SDL_WINDOWEVENT:
            switch (event.window.event) {
            case SDL_WINDOWEVENT_CLOSE: return 1;
            case SDL_WINDOWEVENT_FOCUS_LOST: return 2;
            case SDL_WINDOWEVENT_FOCUS_GAINED: return 3;
            }
            break;
        case SDL_KEYDOWN:
        case SDL_KEYUP:
            out[0] = event.key.keysym.scancode;
            out[1] = event.type == SDL_KEYDOWN;
            out[2] = event.key.repeat;
            out[3] = event.key.keysym.mod;
            return 4;
        case SDL_MOUSEMOTION:
            out[0] = event.motion.x;
            out[1] = event.motion.y;
            out[2] = event.motion.xrel;
            out[3] = event.motion.yrel;
            return 5;
        case SDL_MOUSEBUTTONDOWN:
        case SDL_MOUSEBUTTONUP:
            out[0] = event.button.x;
            out[1] = event.button.y;
            out[2] = event.button.button;
            out[3] = event.type == SDL_MOUSEBUTTONDOWN;
            return 6;
        case SDL_MOUSEWHEEL:
            out[0] = event.wheel.y * (event.wheel.direction == SDL_MOUSEWHEEL_FLIPPED ? -120 : 120);
            return 7;
        }
    }
    return 0;
}

/* SDL software renderer events already use logical frame coordinates.
 * The direct-surface backend needs the inverse of its last presentation fit. */
int recoil_window_logical_coords(int *x,int *y,int fw,int fh) {
    if (direct_surface) {
        int ww,wh;
        SDL_GetWindowSize(window,&ww,&wh);
        SDL_Surface *surface=SDL_GetWindowSurface(window);
        if (!surface) return 0;
        return recoil_window_map_coords(x,y,ww,wh,surface->w,surface->h,fw,fh);
    }
    return *x>=0 && *x<fw && *y>=0 && *y<fh;
}

/* Queue-only audio: SDL copies PCM and its callback never enters guest/Rust code. */
Uint32 recoil_audio_open(void) {
    if (SDL_InitSubSystem(SDL_INIT_AUDIO) < 0) {
        SDL_Log("Recoil audio init failed: %s", SDL_GetError());
        return 0;
    }
    SDL_AudioSpec want;
    SDL_zero(want);
    want.freq = 48000;
    want.format = AUDIO_S16SYS;
    want.channels = 2;
    want.samples = 512;
    SDL_AudioDeviceID device = SDL_OpenAudioDevice(NULL, 0, &want, NULL, 0);
    if (!device) {
        SDL_Log("Recoil audio device failed: %s", SDL_GetError());
        SDL_QuitSubSystem(SDL_INIT_AUDIO);
        return 0;
    }
    SDL_PauseAudioDevice(device, 0);
    SDL_Log("Recoil PCM output opened (48 kHz stereo)");
    return device;
}
void recoil_audio_close(Uint32 device) {
    SDL_CloseAudioDevice(device);
    SDL_QuitSubSystem(SDL_INIT_AUDIO);
}
Uint32 recoil_audio_queued(Uint32 device) { return SDL_GetQueuedAudioSize(device); }
int recoil_audio_queue(Uint32 device, const Sint16 *samples, Uint32 bytes) {
    return SDL_QueueAudio(device, samples, bytes);
}
