//! One-shot display capture with Windows.Graphics.Capture. Windows draws its
//! own border around the captured display while the session is open.

use std::time::{Duration, Instant};

use falcon_protocol::Rect;
use windows::Graphics::Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ,
    D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
    D3D11CreateDevice, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::core::{Interface, factory};

use crate::windows_list::monitors;

pub struct Screenshot {
    pub png: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// Capture one display, identified as in [`crate::displays`].
pub fn capture_display(id: u32) -> Result<Screenshot, String> {
    let (monitor, _) = monitors()
        .into_iter()
        .find(|(_, d)| d.id == id)
        .ok_or_else(|| format!("there is no display {id}"))?;
    let (width, height, rgb) = grab(monitor).map_err(|e| format!("screen capture failed: {e}"))?;
    encode(width, height, &rgb)
}

/// Capture the part of one display that `region` covers, shrunk to at most
/// 1280 pixels wide to keep model requests small.
pub fn capture_region(region: Rect) -> Result<Screenshot, String> {
    let (cx, cy) = (region.x + region.width / 2, region.y + region.height / 2);
    let (monitor, display) = monitors()
        .into_iter()
        .find(|(_, d)| {
            let b = d.bounds;
            cx >= b.x && cx < b.x + b.width && cy >= b.y && cy < b.y + b.height
        })
        .ok_or("that region is off screen")?;
    let (full_w, full_h, rgb) = grab(monitor).map_err(|e| format!("screen capture failed: {e}"))?;
    let b = display.bounds;
    let clamp = |v: i32, max: u32| v.clamp(0, max as i32) as usize;
    let (left, top) = (clamp(region.x - b.x, full_w), clamp(region.y - b.y, full_h));
    let right = clamp(region.x - b.x + region.width, full_w);
    let bottom = clamp(region.y - b.y + region.height, full_h);
    let step = (right - left).div_ceil(1280).max(1);
    let (width, height) = ((right - left) / step, (bottom - top) / step);
    if width == 0 || height == 0 {
        return Err("that region is empty".into());
    }
    let mut out = Vec::with_capacity(width * height * 3);
    for y in 0..height {
        for x in 0..width {
            let i = ((top + y * step) * full_w as usize + left + x * step) * 3;
            out.extend_from_slice(&rgb[i..i + 3]);
        }
    }
    encode(width as u32, height as u32, &out)
}

fn encode(width: u32, height: u32, rgb: &[u8]) -> Result<Screenshot, String> {
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    encoder
        .write_header()
        .and_then(|mut w| w.write_image_data(rgb))
        .map_err(|e| e.to_string())?;
    Ok(Screenshot { png, width, height })
}

/// Returns tightly packed RGB pixels.
fn grab(
    monitor: windows::Win32::Graphics::Gdi::HMONITOR,
) -> windows::core::Result<(u32, u32, Vec<u8>)> {
    unsafe {
        let mut device = None;
        let mut context = None;
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )?;
        let (device, context) = (device.unwrap(), context.unwrap());
        let dxgi: IDXGIDevice = device.cast()?;
        let winrt: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&dxgi)?.cast()?;

        let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        let item: GraphicsCaptureItem = interop.CreateForMonitor(monitor)?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &winrt,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            1,
            item.Size()?,
        )?;
        let session = pool.CreateCaptureSession(&item)?;
        session.StartCapture()?;

        let deadline = Instant::now() + Duration::from_secs(3);
        let frame = loop {
            match pool.TryGetNextFrame() {
                Ok(frame) => break frame,
                Err(e) if Instant::now() > deadline => return Err(e),
                Err(_) => std::thread::sleep(Duration::from_millis(5)),
            }
        };
        let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
        let texture: ID3D11Texture2D = access.GetInterface()?;
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        texture.GetDesc(&mut desc);
        desc.Usage = D3D11_USAGE_STAGING;
        desc.BindFlags = 0;
        desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
        desc.MiscFlags = 0;
        let mut staging = None;
        device.CreateTexture2D(&desc, None, Some(&mut staging))?;
        let staging = staging.unwrap();
        context.CopyResource(&staging, &texture);

        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
        let (width, height) = (desc.Width as usize, desc.Height as usize);
        let mut rgb = Vec::with_capacity(width * height * 3);
        for row in 0..height {
            let start = mapped
                .pData
                .cast::<u8>()
                .add(row * mapped.RowPitch as usize);
            for bgra in std::slice::from_raw_parts(start, width * 4)
                .as_chunks::<4>()
                .0
            {
                rgb.extend_from_slice(&[bgra[2], bgra[1], bgra[0]]);
            }
        }
        context.Unmap(&staging, 0);
        session.Close()?;
        pool.Close()?;
        Ok((desc.Width, desc.Height, rgb))
    }
}
