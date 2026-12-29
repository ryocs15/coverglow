//! Picture files through Windows' own decoders: covers and wallpapers, any format Windows opens.

use crate::draw::image::{Image, Rgb};
use crate::win::com;
use std::path::Path;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat24bppBGR, GUID_WICPixelFormat32bppBGRA,
    IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapEncoderNoCache, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance};
use windows::Win32::Foundation::GENERIC_WRITE;
use windows::core::{HSTRING, Result};

/// The first picture in the file, without transparency; None if it can't be read.
pub fn decode(bytes: &[u8]) -> Option<Rgb> {
    com(COINIT_APARTMENTTHREADED);
    try_decode(bytes).ok().flatten()
}

pub fn decode_file(path: &Path) -> Option<Rgb> {
    decode(&std::fs::read(path).ok()?)
}

/// Save a picture as PNG.
pub fn write_png(path: &Path, img: &Rgb) -> std::io::Result<()> {
    com(COINIT_APARTMENTTHREADED);
    try_write(path, img).map_err(|e| std::io::Error::other(format!("{e:?}")))
}

fn try_write(path: &Path, img: &Rgb) -> Result<()> {
    let bgr: Vec<u8> = img.data.as_chunks::<3>().0.iter().flat_map(|[r, g, b]| [*b, *g, *r]).collect();
    // SAFETY: every pointer is to a live local; bgr has h rows of w * 3 bytes.
    unsafe {
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = factory.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(path), GENERIC_WRITE.0)?;
        let file = factory.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        file.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        file.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or_else(windows::core::Error::empty)?;
        frame.Initialize(None)?;
        frame.SetSize(img.w as u32, img.h as u32)?;
        let mut format = GUID_WICPixelFormat24bppBGR;
        frame.SetPixelFormat(&mut format)?;
        frame.WritePixels(img.h as u32, img.w as u32 * 3, &bgr)?;
        frame.Commit()?;
        file.Commit()
    }
}

fn try_decode(bytes: &[u8]) -> Result<Option<Rgb>> {
    // SAFETY: the stream reads `bytes` and is gone before this function returns; `pixels` has
    // exactly the size given to CopyPixels.
    unsafe {
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = factory.CreateStream()?;
        stream.InitializeFromMemory(bytes)?;
        let decoder =
            factory.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        let picture = factory.CreateFormatConverter()?;
        // with alpha and then without: straight to 24 bits could mix transparent parts with black
        let (format, dither) = (&GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone);
        picture.Initialize(&decoder.GetFrame(0)?, format, dither, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let (mut w, mut h) = (0, 0);
        picture.GetSize(&mut w, &mut h)?;
        if w == 0 || h == 0 || w as u64 * h as u64 > 200_000_000 {
            return Ok(None); // not a sane cover or wallpaper
        }
        let mut pixels = vec![0; w as usize * h as usize * 4];
        picture.CopyPixels(std::ptr::null(), w * 4, &mut pixels)?;
        let data = pixels.as_chunks::<4>().0.iter().flat_map(|[b, g, r, _]| [*r, *g, *b]).collect();
        Ok(Some(Image { w: w as usize, h: h as usize, data }))
    }
}
