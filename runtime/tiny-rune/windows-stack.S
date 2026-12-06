// Windows x64 grows the stack one guard page at a time. Clang passes the
// allocation size in rax and adjusts rsp itself after this probe returns.
.text
.globl ___chkstk_ms
___chkstk_ms:
    pushq %rcx
    pushq %rax
    leaq 24(%rsp), %rcx
1:
    cmpq $4096, %rax
    jbe 2f
    subq $4096, %rcx
    testb $0, (%rcx)
    subq $4096, %rax
    jmp 1b
2:
    subq %rax, %rcx
    testb $0, (%rcx)
    popq %rax
    popq %rcx
    ret
