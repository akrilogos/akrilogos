#include <assert.h>
#include <errno.h>
#include <pthread.h>

int __real_pthread_create(pthread_t *, const pthread_attr_t *, void *(*)(void *), void *);

int __wrap_pthread_create(pthread_t *thread, const pthread_attr_t *attributes,
                          void *(*entry)(void *), void *argument) {
    static unsigned attempts;
    assert(attempts < 2);
    if (++attempts == 1) {
        return EAGAIN;
    }
    return __real_pthread_create(thread, attributes, entry, argument);
}
