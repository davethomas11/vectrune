#ifndef VECTRUNE_EXTENSION_V1_H
#define VECTRUNE_EXTENSION_V1_H

#include <stddef.h>
#include <stdint.h>

#ifdef _WIN32
#define VECTRUNE_EXTENSION_EXPORT __declspec(dllexport)
#else
#define VECTRUNE_EXTENSION_EXPORT __attribute__((visibility("default")))
#endif

#ifdef __cplusplus
extern "C" {
#endif

/*
 * Experimental C ABI v1 for approved native extensions in Rune REST apps.
 * A library must export all five functions below with C linkage. Every response
 * is UTF-8 JSON, including error responses, and is owned by the extension until
 * released by vectrune_extension_free. A zero status indicates success.
 *
 * Input buffers are borrowed for the duration of a call. On successful create,
 * the extension writes a non-null instance; on failure it must write NULL.
 * The experimental host limits each serialized input and response to 8 MiB.
 * Calls on one instance are serialized by the host. Destroy must stop and join
 * any extension-owned threads before returning. No exception or panic may
 * cross this boundary.
 */
typedef struct vectrune_extension_buffer_v1 {
    uint8_t *data;
    size_t len;
} vectrune_extension_buffer_v1;

VECTRUNE_EXTENSION_EXPORT uint32_t vectrune_extension_abi_version(void);
VECTRUNE_EXTENSION_EXPORT int32_t vectrune_extension_create(
    const uint8_t *config, size_t config_len, void **instance,
    vectrune_extension_buffer_v1 *response);
VECTRUNE_EXTENSION_EXPORT int32_t vectrune_extension_invoke(
    void *instance, const uint8_t *request, size_t request_len,
    vectrune_extension_buffer_v1 *response);
VECTRUNE_EXTENSION_EXPORT void vectrune_extension_free(vectrune_extension_buffer_v1 response);
VECTRUNE_EXTENSION_EXPORT void vectrune_extension_destroy(void *instance);

#ifdef __cplusplus
}
#endif

#endif
