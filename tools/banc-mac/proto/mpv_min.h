// Structures de l'API de rendu libmpv utilisées par proto.swift (copie minimale de render.h et
// render_gl.h : libmpv est chargée à l'exécution, ses en-têtes ne sont pas installés).
#include <stdint.h>

typedef struct { int type; void *data; } MpvRenderParam;
typedef struct {
    void *(*get_proc_address)(void *ctx, const char *name);
    void *get_proc_address_ctx;
} MpvOpenGLInitParams;
typedef struct { int fbo; int w; int h; int internal_format; } MpvOpenGLFbo;
typedef struct { uint64_t flags; int64_t target_time; } MpvFrameInfo;
