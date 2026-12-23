// GTK owns the parent surface. Give Vulkan a separate buffer queue under it.
// The registry is only used during setup. The trial owns one window until exit.
#include <wayland-client.h>
#include <string.h>

struct globals {
    struct wl_compositor *compositor;
    struct wl_subcompositor *sub;
};

static void bind_global(void *state, struct wl_registry *registry, uint32_t id,
                        const char *interface, uint32_t version) {
    struct globals *g = state;
    if (!strcmp(interface, "wl_compositor") && version >= 3)
        g->compositor = wl_registry_bind(registry, id, &wl_compositor_interface, 3);
    if (!strcmp(interface, "wl_subcompositor"))
        g->sub = wl_registry_bind(registry, id, &wl_subcompositor_interface, 1);
}

static void removed(void *state, struct wl_registry *registry, uint32_t id) {
    (void)state;
    (void)registry;
    (void)id;
}

struct wl_surface *underlay(struct wl_display *display, struct wl_surface *parent, int scale) {
    struct globals g = {0};
    struct wl_registry *registry = wl_display_get_registry(display);
    const struct wl_registry_listener listener = {bind_global, removed};
    wl_registry_add_listener(registry, &listener, &g);
    int ok = wl_display_roundtrip(display);
    wl_registry_destroy(registry);
    if (ok < 0 || !g.compositor || !g.sub) return NULL;
    struct wl_surface *child = wl_compositor_create_surface(g.compositor);
    struct wl_subsurface *layer = wl_subcompositor_get_subsurface(g.sub, child, parent);
    wl_subsurface_place_below(layer, parent);
    wl_subsurface_set_desync(layer);
    wl_surface_set_buffer_scale(child, scale);
    struct wl_region *empty = wl_compositor_create_region(g.compositor);
    wl_surface_set_input_region(child, empty);
    wl_region_destroy(empty);
    wl_subcompositor_destroy(g.sub);
    wl_compositor_destroy(g.compositor);
    return child;
}
