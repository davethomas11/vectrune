ENTRY(_start)
PHDRS {
    kernel PT_LOAD FLAGS(5);
    memory PT_LOAD FLAGS(6);
}
SECTIONS {
    . = 0x40080000;
    .text : { *(.text.start) *(.text .text.*) } :kernel
    .rodata : { *(.rodata .rodata.*) *(.data.rel.ro .data.rel.ro.*) *(.got .got.*) } :kernel
    .data : { *(.data .data.*) } :memory
    .bss (NOLOAD) : { *(.bss .bss.*) } :memory
    . = ALIGN(16);
    .stack (NOLOAD) : {
        . += tiny_stack_size;
        stack_top = .;
    } :memory
}
