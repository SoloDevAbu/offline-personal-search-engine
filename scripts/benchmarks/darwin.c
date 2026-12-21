// Test harness only. Read process accounting without requesting a Mach task port.
#include <libproc.h>
#include <stdint.h>
#include <sys/resource.h>

int process_usage(int pid, uint64_t *result) {
    struct rusage_info_v2 info = {0};
    int status = proc_pid_rusage(pid, RUSAGE_INFO_V2, (rusage_info_t *)&info);
    if (status == 0) {
        result[0] = info.ri_phys_footprint;
        result[1] = info.ri_diskio_bytesread;
        result[2] = info.ri_diskio_byteswritten;
    }
    return status;
}
