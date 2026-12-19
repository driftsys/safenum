/* The declarations of <string.h> that the headers of CMSIS-DSP use. The
   target has no C library, and the functions measured here call none. */
#ifndef COMPARE_STRING_H
#define COMPARE_STRING_H
#include <stddef.h>
void *memcpy(void *, const void *, size_t);
void *memset(void *, int, size_t);
#endif
