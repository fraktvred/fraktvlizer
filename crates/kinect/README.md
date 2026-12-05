# kinect

Fraktvlizer's Azure Kinect depth camera. The crate reads the depth camera over USB with `nusb` (pure Rust, no libusb) and decodes its frames in the app, on the GPU or the CPU. It needs no Microsoft SDK and no depth engine. `NOTICE.md` credits the work it ports.

The depth camera needs **USB 3**. On USB 2 it shows only a camera that sends nothing.

The Kinect's colour camera and its microphone array are ordinary USB devices. The Camera source and the audio input use them like any webcam or microphone, with nothing from this crate.

## macOS

Works as is. Checked on an M3 Pro.

## Linux

Untested on hardware. By default only root may open a USB device. Give everyone access to the depth camera (USB ID `045e:097c`) with a udev rule:

```sh
echo 'SUBSYSTEM=="usb", ATTRS{idVendor}=="045e", ATTRS{idProduct}=="097c", MODE="0666"' \
  | sudo tee /etc/udev/rules.d/99-azure-kinect-depth.rules
sudo udevadm control --reload-rules && sudo udevadm trigger
```

Then unplug the Kinect and plug it in again. Without the rule, a Depth clip's inspector says the depth camera did not start, with a permission error.

## Windows

Depth, infrared and the colour camera side by side checked on Windows 11 (2026-12-05). `nusb` talks to a USB device through the WinUSB driver. It turns on WinUSB's RAW_IO, which takes at most 2 MiB per read, so a frame is read in pieces there (`device.rs`, `MOST_PER_READ`).

1. Plug the Kinect in and try a Depth clip first. The Kinect's firmware asks Windows for WinUSB by itself; on the machine it was checked on, the depth camera came up bound to WinUSB with nothing installed.
2. If the inspector says the depth camera did not start, bind WinUSB to the depth camera with [Zadig](https://zadig.akeo.ie):
   - Options › List All Devices.
   - Pick "Azure Kinect Depth Camera" (USB ID `045E 097C`, interface 0).
   - Choose WinUSB and press Replace Driver.

   Leave the colour camera and the microphone array alone; Windows' own drivers serve them.

If the colour camera shows a frozen picture with its lower part green, or never starts, it is losing data on its USB port: try a port on another USB controller, plugged in directly (on an AMD mainboard, the chipset's ports failed and the CPU's own worked). A colour camera that hung stays hung until the Kinect is unplugged and plugged in again.
