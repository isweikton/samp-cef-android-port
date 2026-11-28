#ifndef SAMPCEF_H
#define SAMPCEF_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define SAMPCEF_FRAME_SWAP_RED_BLUE 1u
#define SAMPCEF_FRAME_FORCE 2u
#define SAMPCEF_FRAME_FLIP_Y 4u

typedef struct sampcef_host {
    uint32_t size;
    int (*object_position)(int32_t object_id, float *xyz);
    void (*input_blocked)(int blocked);
    void (*browser_destroyed)(uint32_t browser_id);
    void (*browser_created)(uint32_t browser_id, int32_t status_code);
} sampcef_host_t;

int sampcef_initialize(const char *game_dir, const sampcef_host_t *host);
void sampcef_shutdown(void);

void sampcef_connect(const char *host, uint16_t game_port);
void sampcef_disconnect(void);

void sampcef_process(void);
void sampcef_set_game_state(int menu_active, float sfx_volume, int input_active);
void sampcef_set_listener(const float *position, const float *front, const float *up, const float *velocity);
void sampcef_set_window_active(int active);

int sampcef_input_blocked(void);
int sampcef_input_available(uint32_t browser);

int sampcef_attached_objects(int32_t *out, int capacity);
int sampcef_object_browsers(int32_t object_id, uint32_t *out, int capacity);
int sampcef_browser_texture(uint32_t browser, char *out, int capacity, int32_t *scale);
int sampcef_browser_attach_texture(uint32_t browser, int raster_width, int raster_height, int *out_width, int *out_height);
int sampcef_browser_frame(uint32_t browser, void *dst, int dst_stride, int width, int height, uint32_t flags);
int sampcef_browser_visible(uint32_t browser);

void sampcef_on_gl_reset(void);

#ifdef __cplusplus
}
#endif

#endif
