.section .text.start,"ax"
.global _start
_start:
#if defined(__aarch64__)
    bl linux_main
#elif defined(__x86_64__)
    and $-16, %rsp
    call linux_main

.global restore_signal
restore_signal:
    mov $15, %eax
    syscall
    ud2
#endif
