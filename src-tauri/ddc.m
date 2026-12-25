// DDC/CI over I2C: commands a display takes over its own video cable, such as its power mode.
// Apple silicon only. The transport (IOAVService, the packet layout and the reply check) is
// ported from m1ddc, MIT, Copyright (c) 2021 waydabber (see THIRD_PARTY_NOTICES.md).
//
// A display is found by its identity, never by its position: each external port's EDID is read
// and compared with the vendor, model and serial asked for, which are the ones CoreGraphics
// reports. Two ports that match equally are refused, so a command can't reach another display.
#import <Foundation/Foundation.h>
#import <IOKit/IOKitLib.h>
#include <dlfcn.h>

typedef CFTypeRef AVService;
typedef AVService (*CreateService)(CFAllocatorRef, io_service_t);
typedef IOReturn (*TransferI2C)(AVService, uint32_t chip, uint32_t offset, void *buffer, uint32_t size);
static CreateService createService;
static TransferI2C readI2C, writeI2C;

enum { DDC_MISSING = -1, DDC_AMBIGUOUS = -2, DDC_FAILED = -3, DDC_UNSUPPORTED = -4, DDC_NO_SYSTEM = -5 };

// IOKit doesn't declare these. An Intel Mac, or a later macOS, may not have them.
static bool available(void) {
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        createService = (CreateService)dlsym(RTLD_DEFAULT, "IOAVServiceCreateWithService");
        readI2C = (TransferI2C)dlsym(RTLD_DEFAULT, "IOAVServiceReadI2C");
        writeI2C = (TransferI2C)dlsym(RTLD_DEFAULT, "IOAVServiceWriteI2C");
    });
    return createService && readI2C && writeI2C;
}
static bool textIs(io_service_t entry, CFStringRef key, CFStringRef wanted) {
    CFTypeRef value = IORegistryEntryCreateCFProperty(entry, key, kCFAllocatorDefault, 0);
    bool same = value && CFGetTypeID(value) == CFStringGetTypeID() && CFEqual(value, wanted);
    if (value) CFRelease(value);
    return same;
}
static bool isDisplay(AVService service, uint32_t vendor, uint32_t model, uint32_t serial) {
    static const UInt8 header[8] = {0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x00};
    UInt8 e[128] = {0}, sum = 0;
    if (readI2C(service, 0x50, 0, e, sizeof(e)) || memcmp(e, header, sizeof(header))) return false;
    for (size_t i = 0; i < sizeof(e); i++) sum += e[i];
    uint32_t itsSerial = (uint32_t)e[12] | (uint32_t)e[13] << 8 | (uint32_t)e[14] << 16 | (uint32_t)e[15] << 24;
    return sum == 0 && vendor == (uint32_t)(e[8] << 8 | e[9]) && model == (uint32_t)(e[10] | e[11] << 8) && serial == itsSerial;
}
// The display's port, owned by the caller, and the chip address its commands go to.
static int openDisplay(uint32_t vendor, uint32_t model, uint32_t serial, AVService *found, uint32_t *chip) {
    *found = NULL;
    if (!available()) return DDC_NO_SYSTEM;
    io_iterator_t ports = 0;
    if (IOServiceGetMatchingServices(kIOMainPortDefault, IOServiceMatching("DCPAVServiceProxy"), &ports)) return DDC_MISSING;
    int matches = 0;
    for (io_service_t port; (port = IOIteratorNext(ports)); IOObjectRelease(port)) {
        if (!textIs(port, CFSTR("Location"), CFSTR("External"))) continue;
        AVService service = createService(kCFAllocatorDefault, port);
        if (!service) continue;
        if (!isDisplay(service, vendor, model, serial) || ++matches > 1) { CFRelease(service); continue; }
        io_registry_entry_t parent = 0;
        *chip = 0x37;
        if (!IORegistryEntryGetParentEntry(port, kIOServicePlane, &parent)) {
            // Behind this HDMI converter, commands go through the converter's own address.
            if (textIs(parent, CFSTR("EPICProviderClass"), CFSTR("AppleDCPMCDP29XX"))) *chip = 0xB7;
            IOObjectRelease(parent);
        }
        *found = service;
    }
    IOObjectRelease(ports);
    if (matches == 1) return 0;
    if (*found) { CFRelease(*found); *found = NULL; }
    return matches ? DDC_AMBIGUOUS : DDC_MISSING;
}
static IOReturn sendPacket(AVService service, uint32_t chip, UInt8 *packet, uint32_t size) {
    IOReturn result = kIOReturnSuccess;
    for (int i = 0; i < 2 && !result; i++) { usleep(10000); result = writeI2C(service, chip, 0x51, packet, size); }
    return result;
}
static int readValue(AVService service, uint32_t chip, UInt8 code, int *max) {
    for (int attempt = 0; attempt < 4; attempt++) {
        if (attempt) usleep(50000);
        UInt8 ask[4] = {0x82, 0x01, code, (UInt8)(0x6E ^ 0x51 ^ 0x82 ^ 0x01 ^ code)}, r[12] = {0};
        if (sendPacket(service, chip, ask, sizeof(ask))) continue;
        usleep(50000);
        if (readI2C(service, chip, 0x51, r, sizeof(r))) continue;
        // Some displays put the sub-address where the length belongs; the checksum still counts 0x88.
        if (r[0] != 0x6E || (r[1] != 0x88 && r[1] != 0x51) || r[2] != 0x02 || r[4] != code) continue;
        UInt8 sum = 0x50 ^ 0x6E ^ 0x88;
        for (int i = 2; i < 10; i++) sum ^= r[i];
        if (sum != r[10]) continue;
        if (r[3] == 1) return DDC_UNSUPPORTED;
        if (r[3]) continue;
        if (max) *max = r[6] << 8 | r[7];
        return r[8] << 8 | r[9];
    }
    return DDC_FAILED;
}

// A setting's value (0 or more), or one of the errors above.
int ew_ddc_get(uint32_t vendor, uint32_t model, uint32_t serial, uint8_t code, int *max) {
    AVService service; uint32_t chip;
    int result = openDisplay(vendor, model, serial, &service, &chip);
    if (result) return result;
    result = readValue(service, chip, code, max);
    CFRelease(service);
    return result;
}
// 0 once the display's port took the command, or one of the errors above.
int ew_ddc_set(uint32_t vendor, uint32_t model, uint32_t serial, uint8_t code, uint16_t value) {
    AVService service; uint32_t chip;
    int result = openDisplay(vendor, model, serial, &service, &chip);
    if (result) return result;
    UInt8 hi = (UInt8)(value >> 8), lo = (UInt8)value;
    UInt8 packet[6] = {0x84, 0x03, code, hi, lo, (UInt8)(0x6E ^ 0x51 ^ 0x84 ^ 0x03 ^ code ^ hi ^ lo)};
    if (sendPacket(service, chip, packet, sizeof(packet))) result = DDC_FAILED;
    CFRelease(service);
    return result;
}
