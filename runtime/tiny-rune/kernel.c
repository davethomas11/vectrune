#include "http.h"

// The first PL011 on the ARM64 QEMU virt machine.
static volatile unsigned *const uart = (void *)0x09000000;
enum {
    DATA = 0x00 / 4, FLAGS = 0x18 / 4, INTEGER_BAUD = 0x24 / 4,
    FRACTION_BAUD = 0x28 / 4, LINE_CONTROL = 0x2c / 4, CONTROL = 0x30 / 4,
    INTERRUPT_MASK = 0x38 / 4, INTERRUPT_CLEAR = 0x44 / 4,
    RX_EMPTY = 1 << 4, TX_FULL = 1 << 5,
};

long transport_read(int stream, char *buffer, size_t length) {
    (void)stream;
    (void)length;
    while (uart[FLAGS] & RX_EMPTY) {}
    *buffer = (char)uart[DATA];
    return 1;
}

void transport_write(int stream, const char *buffer, size_t length) {
    (void)stream;
    for (size_t index = 0; index < length; index++) {
        while (uart[FLAGS] & TX_FULL) {}
        uart[DATA] = (unsigned char)buffer[index];
    }
}

void kernel_main(void) {
    uart[CONTROL] = 0;
    uart[INTERRUPT_MASK] = 0;
    uart[INTERRUPT_CLEAR] = 0x7ff;
    // A 24 MHz UART clock at 115200 baud, 8 data bits, FIFO enabled.
    uart[INTEGER_BAUD] = 13;
    uart[FRACTION_BAUD] = 1;
    uart[LINE_CONTROL] = 0x70;
    uart[CONTROL] = 0x301;
    for (;;)
        serve_request(0);
}
