//! Picture files through Windows' own decoders: covers and wallpapers, any format Windows opens.

use crate::draw::image::{Image, Rgb};
use crate::win::com;
use std::path::Path;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppBGRA, IWICImagingFactory, WICBitmapDitherTypeNone,
    WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance};
use windows::core::Result;

/// The first picture in the file, without transparency; None if it can't be read.
pub fn decode(bytes: &[u8]) -> Option<Rgb> {
    com(COINIT_APARTMENTTHREADED);
    try_decode(bytes).ok().flatten()
}

pub fn decode_file(path: &Path) -> Option<Rgb> {
    decode(&std::fs::read(path).ok()?)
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
