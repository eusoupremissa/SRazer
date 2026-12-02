#include <array>
#include <cassert>
#include <cerrno>
#include <cstdarg>
#include <cstdint>
#include <cstring>
#include <linux/hidraw.h>
#include <linux/input.h>
#include <sys/ioctl.h>

extern "C" int srazer_kraken_led(int fd, int on);

static bool wrong_id = false;
static bool wrong_width = false;
static bool reject_write = false;
static int writes = 0;
static std::array<std::uint8_t, 9> sent{};

extern "C" int __wrap_ioctl(int fd, unsigned long request, ...) {
    assert(fd == 3);
    va_list arguments;
    va_start(arguments, request);
    if (request == HIDIOCGRAWINFO) {
        auto& info = *va_arg(arguments, hidraw_devinfo*);
        info.bustype = BUS_USB;
        info.vendor = 0x1532;
        info.product = wrong_id ? 0x0528 : 0x0527;
    } else if (request == HIDIOCGRDESCSIZE) {
        *va_arg(arguments, int*) = 8;
    } else if (request == HIDIOCGRDESC) {
        auto& desc = *va_arg(arguments, hidraw_report_descriptor*);
        const std::uint8_t data[]{0x85, 0x50, 0x75, 8, 0x95, std::uint8_t(wrong_width ? 7 : 8), 0x91, 0x02};
        std::memcpy(desc.value, data, sizeof data);
    } else {
        assert(request == HIDIOCSOUTPUT(sent.size()));
        const auto* report = va_arg(arguments, std::uint8_t*);
        ++writes;
        std::memcpy(sent.data(), report, sent.size());
        if (reject_write) {
            va_end(arguments);
            errno = EPIPE;
            return -1;
        }
    }
    va_end(arguments);
    return 0;
}

int main() {
    using Report = std::array<std::uint8_t, 9>;
    assert(srazer_kraken_led(3, true) == 0);
    assert((sent == Report{0x50, 0x01}));
    assert(srazer_kraken_led(3, false) == 0);
    assert((sent == Report{0x50, 0x00}));
    assert(writes == 2);
    wrong_id = true;
    assert(srazer_kraken_led(3, true) == -ENODEV);
    wrong_id = false;
    wrong_width = true;
    assert(srazer_kraken_led(3, true) == -EPROTO);
    assert(writes == 2);
    wrong_width = false;
    reject_write = true;
    assert(srazer_kraken_led(3, true) == -EPIPE);
    assert(writes == 3);
}
