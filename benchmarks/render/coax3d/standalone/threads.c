// macOS cumulative per-thread CPU nanoseconds. The driver keeps only name aggregates.
#include <libproc.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    for (int i = 1; i < argc; i++) {
        int pid = atoi(argv[i]);
        uint64_t ids[1024];
        int n = proc_pidinfo(pid, PROC_PIDLISTTHREADS, 0, ids, sizeof ids);
        if (n <= 0) {
            perror("proc_pidinfo");
            return 1;
        }
        if (n == sizeof ids) return 1;
        for (size_t j = 0; j < (size_t)n / sizeof *ids; j++) {
            struct proc_threadinfo info = {0};
            if (proc_pidinfo(pid, PROC_PIDTHREADINFO, ids[j], &info, sizeof info) == sizeof info)
                printf("%d %llu %llu %s\n", pid, ids[j],
                       info.pth_user_time + info.pth_system_time, info.pth_name);
        }
    }
}
