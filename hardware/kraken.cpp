#include <algorithm>
#include <array>
#include <cerrno>
#include <cstdint>
#include <linux/hidraw.h>
#include <linux/input.h>
#include <sys/ioctl.h>
#include <unistd.h>

namespace {
constexpr std::uint8_t led_report = 0x50;
constexpr std::size_t led_payload_bytes = 8;

// Both the report ID and payload width are verified before sending a vendor command.
bool has_led_report(const hidraw_report_descriptor& descriptor) {
    unsigned report_id = 0, report_size = 0, report_count = 0;
    unsigned bits = 0;
    for (std::size_t cursor = 0; cursor < descriptor.size;) {
        const auto prefix = descriptor.value[cursor++];
        if (prefix == 0xfe || prefix == 0xa4 || prefix == 0xb4) {
            return false; // shortcut: current 0527 descriptor has no long items or global stack.
        }
        const unsigned size = (prefix & 3) == 3 ? 4 : prefix & 3;
        if (cursor + size > descriptor.size) {
            return false;
        }
        std::uint32_t value = 0;
        for (unsigned byte = 0; byte < size; ++byte) {
            value |= std::uint32_t(descriptor.value[cursor++]) << (byte * 8);
        }
        switch (prefix & 0xfc) {
            case 0x74: report_size = value; break;
            case 0x84: report_id = value; break;
            case 0x94: report_count = value; break;
            case 0x90:
                if (report_id == led_report) {
                    if (report_size > 64 || report_count > 64) {
                        return false;
                    }
                    bits += report_size * report_count;
                }
                break;
        }
    }
    return bits == led_payload_bytes * 8;
}
}

extern "C" int srazer_kraken_poll(int fd) {
    constexpr std::array<std::uint8_t, 3> spatial_press{0x02, 0x10, 0x00};
    std::array<std::uint8_t, 64> report{};
    int presses = 0;
    for (int attempt = 0; attempt < 32; ++attempt) {
        const auto read_size = read(fd, report.data(), report.size());
        if (read_size == 0) {
            return -ENODEV;
        }
        if (read_size < 0) {
            if (errno == EAGAIN) {
                break;
            }
            if (errno == EINTR) {
                continue;
            }
            return -errno;
        }
        if (static_cast<std::size_t>(read_size) == spatial_press.size()
            && std::equal(spatial_press.begin(), spatial_press.end(), report.begin())) {
            ++presses;
        }
    }
    return presses;
}

extern "C" int srazer_kraken_check(int fd) {
    hidraw_devinfo device{};
    if (ioctl(fd, HIDIOCGRAWINFO, &device) < 0) {
        return -errno;
    }
    if (device.bustype != BUS_USB || device.vendor != 0x1532 || device.product != 0x0527) {
        return -ENODEV;
    }
    return 0;
}

extern "C" int srazer_kraken_led(int fd, int on) {
    const int verified = srazer_kraken_check(fd);
    if (verified < 0) {
        return verified;
    }
    int size = 0;
    if (ioctl(fd, HIDIOCGRDESCSIZE, &size) < 0) {
        return -errno;
    }
    hidraw_report_descriptor descriptor{};
    if (size <= 0 || static_cast<std::size_t>(size) > sizeof descriptor.value) {
        return -EPROTO;
    }
    descriptor.size = size;
    if (ioctl(fd, HIDIOCGRDESC, &descriptor) < 0) {
        return -errno;
    }
    if (descriptor.size > sizeof descriptor.value || !has_led_report(descriptor)) {
        return -EPROTO;
    }
    std::array<std::uint8_t, led_payload_bytes + 1> report{led_report, std::uint8_t(on != 0)};
    return ioctl(fd, HIDIOCSOUTPUT(report.size()), report.data()) < 0 ? -errno : 0;
}
