.section .text.start,"ax"
.global _start
.global tiny_stack_size
#ifdef TINY_JSON
.equ tiny_stack_size, 262144
#else
.equ tiny_stack_size, 8192
#endif
_start:
    msr daifset, #0xf
#ifdef TINY_JSON
    // The Rust JSON parser uses floating-point instructions for numbers.
    mov x0, #(3 << 20)
    msr cpacr_el1, x0
    isb
#endif
    adrp x0, stack_top
    add x0, x0, :lo12:stack_top
    mov sp, x0
    bl kernel_main
1:  wfe
    b 1b
