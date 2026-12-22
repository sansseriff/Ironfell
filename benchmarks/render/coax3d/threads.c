// macOS only. Report cumulative CPU nanoseconds for threads in Chrome's
// CDP process list. The harness joins snapshots locally by process and thread.
#include <libproc.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    for (int i = 1; i < argc; i++) {
        int pid = atoi(argv[i]);
        uint64_t tids[2048];
        int n = proc_pidinfo(pid, PROC_PIDLISTTHREADS, 0, tids, sizeof(tids));
        if (n <= 0 || n == sizeof(tids)) {
            fprintf(stderr, "Cannot enumerate all Chrome threads for %d\n", pid);
            return 1;
        }
        int found = 0;
        for (size_t j = 0; j < n / sizeof(*tids); j++) {
            struct proc_threadinfo t;
            // Threads can exit between enumeration and the CPU read.
            if (proc_pidinfo(pid, PROC_PIDTHREADINFO, tids[j], &t, sizeof(t)) != sizeof(t))
                continue;
            printf("%d %llu %llu %s\n", pid, tids[j],
                   t.pth_user_time + t.pth_system_time, t.pth_name);
            found++;
        }
        if (!found) return 1;
    }
    return 0;
}
