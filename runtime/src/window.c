/* SDL is used only to present the guest's software pixels and collect input. */
#include <SDL.h>

static SDL_Window *window;
static SDL_Renderer *renderer;
static SDL_Texture *texture;
static int frame_width, frame_height;
static int direct_surface;

static SDL_Rect aspect_fit(int dw, int dh, int sw, int sh) {
    if (dw<=0 || dh<=0 || sw<=0 || sh<=0) return (SDL_Rect){0,0,0,0};
    int w=dw,h=dh;
    if ((long long)w*sh>(long long)h*sw) w=(int)((long long)h*sw/sh);
    else h=(int)((long long)w*sh/sw);
    return (SDL_Rect){(dw-w)/2,(dh-h)/2,w,h};
}

void recoil_window_close(void) {
    SDL_DestroyTexture(texture);
    SDL_DestroyRenderer(renderer);
    SDL_DestroyWindow(window);
    texture = NULL;
    renderer = NULL;
    window = NULL;
    frame_width=frame_height=0;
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
        SDL_Surface *src = SDL_CreateRGBSurfaceWithFormatFrom((void *)pixels,width,height,32,width*4,SDL_PIXELFORMAT_BGRA32);
        if (!src) return -1;
        SDL_SetSurfaceBlendMode(src,SDL_BLENDMODE_NONE);
        SDL_Rect rect=aspect_fit(dst->w,dst->h,width,height);
        int w=rect.w,h=rect.h;
        int rc = 0;
        if (w != dst->w || h != dst->h)
            rc = SDL_FillRect(dst, NULL, 0);
        if (!rc)
            rc = w == width && h == height ? SDL_BlitSurface(src, NULL, dst, &rect)
                                         : SDL_BlitScaled(src, NULL, dst, &rect);
        SDL_FreeSurface(src);
        if (rc>=0) rc=SDL_UpdateWindowSurface(window);
        if (rc>=0) { frame_width=width; frame_height=height; }
        return rc;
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

/* SDL renderer events already use logical coordinates. Direct-surface
 * events use window coordinates: map to the actual aspect-fit frame, not
 * a fixed 640x480 canvas. Relative motion is never transformed here. */
int recoil_window_frame_coords(int *x, int *y) {
    if (frame_width<=0 || frame_height<=0) return 0;
    if (direct_surface) {
        int width, height;
        SDL_GetWindowSize(window, &width, &height);
        SDL_Rect rect=aspect_fit(width,height,frame_width,frame_height);
        if (rect.w<=0 || rect.h<=0 || *x<rect.x || *y<rect.y ||
            *x>=rect.x+rect.w || *y>=rect.y+rect.h) return 0;
        *x=(int)((long long)(*x-rect.x)*frame_width/rect.w);
        *y=(int)((long long)(*y-rect.y)*frame_height/rect.h);
    }
    return *x>=0 && *x<frame_width && *y>=0 && *y<frame_height;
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
