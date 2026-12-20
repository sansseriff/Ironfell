// macOS cumulative retired instructions and cycles. Keep PIDs out of archives.
#include <libproc.h>
#include <sys/resource.h>
#include <stdio.h>
#include <stdlib.h>
int main(int argc,char **argv) {
    for(int i=1;i<argc;i++){
        struct rusage_info_v4 usage = {0};
        if (proc_pid_rusage(atoi(argv[i]),RUSAGE_INFO_V4,(rusage_info_t *)&usage)) {
            perror("proc_pid_rusage");return 1;
        }
        printf("%s %llu %llu\n",argv[i],usage.ri_instructions,usage.ri_cycles);
    }
}
