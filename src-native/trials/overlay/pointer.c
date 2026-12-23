// Keep a virtual mouse attached throughout the private Sway session so GTK
// sees the seat's pointer capability before creating the webview.
#include "virtual-pointer.h"
#include <stdio.h>
#include <string.h>
static struct zwlr_virtual_pointer_manager_v1 *manager;
static void bind_global(void *data, struct wl_registry *registry, uint32_t id,
                        const char *name, uint32_t version) {
    if (!strcmp(name, zwlr_virtual_pointer_manager_v1_interface.name))
        manager = wl_registry_bind(registry, id, &zwlr_virtual_pointer_manager_v1_interface, 1);
}
static void removed(void *data, struct wl_registry *registry, uint32_t id) {}

int main(void) {
    struct wl_display *display = wl_display_connect(NULL);
    if (!display) return 1;
    struct wl_registry *registry = wl_display_get_registry(display);
    const struct wl_registry_listener listener = {bind_global, removed};
    wl_registry_add_listener(registry, &listener, NULL);
    if (wl_display_roundtrip(display) < 0 || !manager) return 2;
    zwlr_virtual_pointer_manager_v1_create_virtual_pointer(manager, NULL);
    if (wl_display_roundtrip(display) < 0) return 3;
    puts("ready");
    fflush(stdout);
    getchar();
    wl_display_disconnect(display);
}
