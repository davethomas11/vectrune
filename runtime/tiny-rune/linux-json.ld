ENTRY(_start)
PHDRS {
    app PT_LOAD FILEHDR PHDRS FLAGS(5);
    memory PT_LOAD FLAGS(6);
    stack PT_GNU_STACK FLAGS(6);
}
SECTIONS {
    . = 0x400000 + SIZEOF_HEADERS;
    .text.start : { *(.text.start) } :app
    .text : { *(.text .text.*) } :app
    .rodata : { *(.rodata .rodata.*) *(.data.rel.ro .data.rel.ro.*) *(.got .got.*) } :app
    /* Map writable data on a separate page without filling the file with padding. */
    . = ALIGN(0x10000) + (ALIGN(., 64) % 0x10000);
    .data : { *(.data .data.*) } :memory
    .bss (NOLOAD) : { *(.bss .bss.*) } :memory
}
