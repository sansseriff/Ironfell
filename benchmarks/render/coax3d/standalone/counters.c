// macOS cumulative counters. PIDs only join endpoints and stay out of archives.
#include <libproc.h>
#include <mach/mach_time.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/resource.h>
#include <unistd.h>

int main(int argc, char **argv) {
    // Optional external CPU load for the scheduling control. Bound its
    // lifetime even if the benchmark driver is interrupted.
    if (argc == 2 && !strcmp(argv[1], "--load")) {
        alarm(10);
        volatile unsigned long long x = 1;
        while (1) x = x * 7 + 1;
    }
    mach_timebase_info_data_t t;
    mach_timebase_info(&t);
    for (int i = 1; i < argc; i++) {
        struct rusage_info_v6 u = {0};
        if (proc_pid_rusage(atoi(argv[i]), RUSAGE_INFO_V6, (rusage_info_t *)&u)) {
            perror("proc_pid_rusage");
            return 1;
        }
        printf("%s %llu %llu %llu %llu %llu %llu %llu %llu %u %u\n",
               argv[i], u.ri_instructions, u.ri_cycles, u.ri_user_time, u.ri_system_time,
               u.ri_user_ptime, u.ri_system_ptime, u.ri_pinstructions, u.ri_pcycles,
               t.numer, t.denom);
    }
}
