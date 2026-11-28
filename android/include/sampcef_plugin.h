#ifndef SAMPCEF_PLUGIN_H
#define SAMPCEF_PLUGIN_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define EXTERNAL_CONTINUE 0
#define EXTERNAL_BREAK 1
#define SAMPCEF_PLUGIN_API_VERSION 2

typedef struct cef_list_value_t cef_list_value_t;

typedef enum cef_value_type_t {
    VTYPE_INVALID = 0,
    VTYPE_NULL = 1,
    VTYPE_BOOL = 2,
    VTYPE_INT = 3,
    VTYPE_DOUBLE = 4,
    VTYPE_STRING = 5,
    VTYPE_LIST = 8
} cef_value_type_t;

typedef void (*BrowserReadyCallback)(uint32_t browser);
typedef int (*EventCallback)(const char *event, cef_list_value_t *arguments);

typedef struct sampcef_api {
    void (*cef_create_browser)(uint32_t id, const char *url, bool hidden, bool focused);
    void (*cef_destroy_browser)(uint32_t id);
    void (*cef_hide_browser)(uint32_t id, bool hide);
    void (*cef_focus_browser)(uint32_t id, bool focus);
    cef_list_value_t *(*cef_create_list)(void);
    void (*cef_emit_event)(const char *event, cef_list_value_t *list);
    void (*cef_subscribe)(const char *event, EventCallback callback);
    bool (*cef_input_available)(uint32_t browser);
    bool (*cef_ready)(void);
    bool (*cef_try_focus_browser)(uint32_t browser);
    bool (*cef_browser_exists)(uint32_t browser);
    bool (*cef_browser_ready)(uint32_t browser);
    void (*cef_on_browser_ready)(uint32_t browser, BrowserReadyCallback callback);
    bool (*cef_gta_window_active)(void);

    uint32_t api_version;
    size_t (*cef_list_size)(const cef_list_value_t *list);
    int (*cef_list_get_type)(const cef_list_value_t *list, size_t index);
    bool (*cef_list_get_bool)(const cef_list_value_t *list, size_t index);
    int32_t (*cef_list_get_integer)(const cef_list_value_t *list, size_t index);
    double (*cef_list_get_double)(const cef_list_value_t *list, size_t index);
    const char *(*cef_list_get_string)(const cef_list_value_t *list, size_t index);
    cef_list_value_t *(*cef_list_get_list)(cef_list_value_t *list, size_t index);
    void (*cef_list_set_null)(cef_list_value_t *list, size_t index);
    void (*cef_list_set_bool)(cef_list_value_t *list, size_t index, bool value);
    void (*cef_list_set_integer)(cef_list_value_t *list, size_t index, int32_t value);
    void (*cef_list_set_double)(cef_list_value_t *list, size_t index, double value);
    void (*cef_list_set_string)(cef_list_value_t *list, size_t index, const char *value);
    void (*cef_list_set_list)(cef_list_value_t *list, size_t index, cef_list_value_t *value);
    void (*cef_list_destroy)(cef_list_value_t *list);
    void (*cef_create_ext_browser)(uint32_t id, const char *texture, const char *url, int32_t scale);
    void (*cef_append_to_object)(uint32_t id, int32_t object_id);
    void (*cef_remove_from_object)(uint32_t id, int32_t object_id);
    void (*cef_load_url)(uint32_t id, const char *url);
    void (*cef_toggle_dev_tools)(uint32_t id, bool enabled);
    void (*cef_always_listen_keys)(uint32_t id, bool listen);
    void (*cef_set_audio_settings)(uint32_t id, float max_distance, float reference_distance);
    void (*cef_emit_server_event)(const char *event, cef_list_value_t *list);
} sampcef_api_t;

void cef_initialize(sampcef_api_t *api);
void cef_samp_mainloop(void);
void cef_dxreset(void);
void cef_connect(void);
void cef_disconnect(void);
void cef_quit(void);
void cef_browser_created(uint32_t browser, int32_t status_code);

#ifdef __cplusplus
}
#endif

#endif
