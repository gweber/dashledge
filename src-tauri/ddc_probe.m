// clang -fobjc-arc ddc.m ddc_probe.m -framework Foundation -framework CoreGraphics -framework IOKit -o probe
// probe list | probe get <display> <code hex> | probe set <display> <code hex> <value>
#import <CoreGraphics/CoreGraphics.h>
#import <Foundation/Foundation.h>
int ew_ddc_get(uint32_t, uint8_t, int *);
int ew_ddc_set(uint32_t, uint8_t, uint16_t);
int main(int n, char **a) {
    if (n == 2 && !strcmp(a[1], "list")) {
        CGDirectDisplayID ids[16]; uint32_t count = 0;
        CGGetOnlineDisplayList(16, ids, &count);
        for (uint32_t i = 0; i < count; i++) {
            int max = -1, power = ew_ddc_get(ids[i], 0xD6, &max), light = ew_ddc_get(ids[i], 0x10, NULL);
            printf("%u %zux%zu main=%d vendor=%u model=%u D6=%d max=%d brightness=%d\n", ids[i], CGDisplayPixelsWide(ids[i]), CGDisplayPixelsHigh(ids[i]),
                CGDisplayIsMain(ids[i]), CGDisplayVendorNumber(ids[i]), CGDisplayModelNumber(ids[i]), power, max, light);
        }
        return 0;
    }
    if (n < 4) return 2;
    uint32_t display = (uint32_t)strtoul(a[2], 0, 10); uint8_t code = (uint8_t)strtoul(a[3], 0, 16);
    if (CGDisplayIsMain(display)) { puts("refused: main display"); return 3; }
    if (!strcmp(a[1], "get")) { int max = -1, v = ew_ddc_get(display, code, &max); printf("%d max=%d\n", v, max); return v < 0; }
    if (!strcmp(a[1], "set") && n == 5) { int r = ew_ddc_set(display, code, (uint16_t)strtoul(a[4], 0, 10)); printf("%d\n", r); return r < 0; }
    return 2;
}
