/* SDL is used only to present the guest's software pixels and collect input. */
#include <SDL.h>

static SDL_Window *window;
static SDL_Renderer *renderer;
static SDL_Texture *texture;
static int frame_width, frame_height;

void recoil_window_close(void) {
    SDL_DestroyTexture(texture);
    SDL_DestroyRenderer(renderer);
    SDL_DestroyWindow(window);
    texture = NULL;
    renderer = NULL;
    window = NULL;
    SDL_Quit();
}

int recoil_window_open(int fullscreen) {
    if (SDL_Init(SDL_INIT_VIDEO) < 0)
        return -1;
    window = SDL_CreateWindow("Recoil", SDL_WINDOWPOS_CENTERED, SDL_WINDOWPOS_CENTERED,
                              640, 480, SDL_WINDOW_RESIZABLE |
                              (fullscreen ? SDL_WINDOW_FULLSCREEN_DESKTOP : 0));
    if (!window)
        return -1;
    renderer = SDL_CreateRenderer(window, -1, SDL_RENDERER_SOFTWARE);
    return renderer ? 0 : -1;
}

const char *recoil_window_error(void) {
    return SDL_GetError();
}

int recoil_window_present(const void *pixels, int width, int height) {
    if (!texture || width != frame_width || height != frame_height) {
        SDL_DestroyTexture(texture);
        texture = SDL_CreateTexture(renderer, SDL_PIXELFORMAT_BGRA32,
                                    SDL_TEXTUREACCESS_STREAMING, width, height);
        if (!texture || SDL_RenderSetLogicalSize(renderer, width, height) < 0)
            return -1;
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
