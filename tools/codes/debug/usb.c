// SPDX-License-Identifier: GPL-3.0-only
//
// Writes what DAP Link tells a computer that it is. The numbers behind the names are those of the USB standard.

#include <stdint.h>
#include <stdio.h>

#define PACKED __attribute__((packed))
#define USB_STRING_DESC(text) {0}
#define NO_DESCRIPTOR 0
#define VERSION_BCD(a, b, c) ((a) << 8 | (b) << 4 | (c))
#define USB_CFG_ATTR_RESERVED 0x80
#define USB_CFG_POWER_MA(current) ((current) / 2)
enum { USB_DTYPE_DEVICE = 1, USB_DTYPE_CONFIGURATION, USB_DTYPE_STRING, USB_DTYPE_INTERFACE, USB_DTYPE_ENDPOINT };
enum { USB_DTYPE_INTERFASEASSOC = 11, USB_DTYPE_HID = 0x21, USB_DTYPE_HID_REPORT, USB_DTYPE_CS_INTERFACE = 0x24 };
enum { USB_CLASS_CDC = 2, USB_CLASS_HID, USB_CLASS_CDC_DATA = 0x0A, USB_CLASS_MISC = 0xEF, USB_CLASS_VENDOR = 0xFF };
enum { USB_SUBCLASS_NONE = 0, USB_SUBCLASS_IAD = 2, USB_PROTO_NONE = 0, USB_PROTO_IAD = 1 };
enum { USB_HID_SUBCLASS_NONBOOT = 0, USB_HID_PROTO_NONBOOT = 0, USB_HID_COUNTRY_NONE = 0 };
enum { USB_CDC_SUBCLASS_ACM = 2, USB_CDC_CALL_MGMT_CAP_DATA_INTF = 2 };
enum { USB_DTYPE_CDC_HEADER = 0, USB_DTYPE_CDC_CALL_MANAGEMENT, USB_DTYPE_CDC_ACM, USB_DTYPE_CDC_UNION = 6 };
enum { USB_EPTYPE_BULK = 2, USB_EPTYPE_INTERRUPT };

struct usb_string_descriptor {
    int nothing;
};
struct PACKED usb_device_descriptor {
    uint8_t bLength, bDescriptorType;
    uint16_t bcdUSB;
    uint8_t bDeviceClass, bDeviceSubClass, bDeviceProtocol, bMaxPacketSize0;
    uint16_t idVendor, idProduct, bcdDevice;
    uint8_t iManufacturer, iProduct, iSerialNumber, bNumConfigurations;
};
struct PACKED usb_config_descriptor {
    uint8_t bLength, bDescriptorType;
    uint16_t wTotalLength;
    uint8_t bNumInterfaces, bConfigurationValue, iConfiguration, bmAttributes, bMaxPower;
};
struct PACKED usb_interface_descriptor {
    uint8_t bLength, bDescriptorType, bInterfaceNumber, bAlternateSetting, bNumEndpoints;
    uint8_t bInterfaceClass, bInterfaceSubClass, bInterfaceProtocol, iInterface;
};
struct PACKED usb_endpoint_descriptor {
    uint8_t bLength, bDescriptorType, bEndpointAddress, bmAttributes;
    uint16_t wMaxPacketSize;
    uint8_t bInterval;
};
struct PACKED usb_hid_descriptor {
    uint8_t bLength, bDescriptorType;
    uint16_t bcdHID;
    uint8_t bCountryCode, bNumDescriptors, bDescriptorType0;
    uint16_t wDescriptorLength0;
};
struct PACKED usb_iad_descriptor {
    uint8_t bLength, bDescriptorType, bFirstInterface, bInterfaceCount;
    uint8_t bFunctionClass, bFunctionSubClass, bFunctionProtocol, iFunction;
};
struct PACKED usb_cdc_header_desc {
    uint8_t bFunctionLength, bDescriptorType, bDescriptorSubType;
    uint16_t bcdCDC;
};
struct PACKED usb_cdc_call_mgmt_desc {
    uint8_t bFunctionLength, bDescriptorType, bDescriptorSubType, bmCapabilities, bDataInterface;
};
struct PACKED usb_cdc_acm_desc {
    uint8_t bFunctionLength, bDescriptorType, bDescriptorSubType, bmCapabilities;
};
struct PACKED usb_cdc_union_desc {
    uint8_t bFunctionLength, bDescriptorType, bDescriptorSubType, bMasterInterface0, bSlaveInterface0;
};

#include "usb.c.inc"

static void write(const char* name, const void* bytes, size_t length) {
    printf("%s: ", name);
    for(size_t i = 0; i < length; i++) printf("%02x", ((const uint8_t*)bytes)[i]);
    printf("\n");
}

int main(void) {
    write("device", &hid_device_desc, sizeof(hid_device_desc));
    write("configuration", &hid_cfg_desc, sizeof(hid_cfg_desc));
    write("report", hid_report_desc, sizeof(hid_report_desc));
    write("capabilities", &usb_bos_hierarchy, sizeof(usb_bos_hierarchy));
    write("windows", &usb_msos_descriptor_set, sizeof(usb_msos_descriptor_set));
}
