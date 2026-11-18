#include <errno.h>
#include <launch.h>
#include <stdlib.h>

static inline int herdr_listener(int *out) {
    int *fds = NULL;
    size_t count = 0;
    int result = launch_activate_socket("Listener", &fds, &count);
    if (result != 0) {
        return result;
    }
    if (fds == NULL || count != 1) {
        free(fds);
        return EINVAL;
    }
    *out = fds[0];
    free(fds);
    return 0;
}
