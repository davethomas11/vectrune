ENTRY(_start)
PHDRS {
    app PT_LOAD FILEHDR PHDRS FLAGS(5);
    stack PT_GNU_STACK FLAGS(6);
}
SECTIONS {
    . = 0x400000 + SIZEOF_HEADERS;
    .text : { *(.text.start) *(.text .text.*) } :app
    .rodata : { *(.rodata .rodata.*) } :app
}
