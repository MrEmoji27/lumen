//! A picture of a page: what is on screen, all of it, or the part the person drags out.

use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;

use base64::Engine as _;
use serde_json::{Value, json};
use windows::Win32::{
    Foundation::GENERIC_WRITE,
    Graphics::Imaging::{
        CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA, IWICBitmapSource, IWICImagingFactory, WICBitmapDitherTypeNone,
        WICBitmapEncoderNoCache, WICBitmapPaletteTypeMedianCut, WICDecodeMetadataCacheOnDemand,
    },
    System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
};
use windows::core::HSTRING;

/// Chromium starts again from the top past 16,384 real pixels: a longer page is taken in slices.
const SLICE: f64 = 8_000.0;
const TALLEST: f64 = 120_000.0;
/// The plain format is four bytes a pixel, and stays on the clipboard until the next copy.
const PLAIN_PIXELS: u32 = 16_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Seen,
    Whole,
    Cut,
}

impl Part {
    pub fn of(word: &str) -> Option<Part> {
        Some(match word {
            "seen" => Part::Seen,
            "whole" => Part::Whole,
            "cut" => Part::Cut,
            _ => return None,
        })
    }
}

/// Lies over the page, in the browser's top layer. Answers with what was dragged out, in the page's own pixels: nothing after Esc.
const DRAG: &str = r#"(()=>{const N='data-lumen-picture',old=document.querySelector('['+N+']');if(old)old.dispatchEvent(new Event('lumen-end'));return new Promise(done=>{
const make=(css,on)=>{const e=document.createElementNS('http://www.w3.org/1999/xhtml','div');e.style.cssText=css;if(on)on.append(e);return e};
const h=make('all:initial;position:fixed;inset:0;width:100vw;height:100vh;margin:0;padding:0;border:0;overflow:hidden;background:transparent;cursor:crosshair;z-index:2147483647;touch-action:none;user-select:none');
h.setAttribute(N,'');h.setAttribute('popover','manual');const r=h.attachShadow({mode:'closed'});
const box=make('position:fixed;left:50vw;top:50vh;width:0;height:0;box-shadow:0 0 0 200vmax rgba(0,0,0,.42)',r);
const tip=make('position:fixed;top:20px;left:50%;transform:translateX(-50%);padding:9px 16px;border-radius:999px;background:#161614;color:#f5f3ec;font:500 13px "Segoe UI Variable Text","Segoe UI",sans-serif;white-space:nowrap;pointer-events:none',r);tip.textContent=__HINT__;
const size=make('position:fixed;padding:3px 8px;border-radius:6px;background:#161614;color:#f5f3ec;font:500 12px "Segoe UI Variable Text","Segoe UI",sans-serif;pointer-events:none;display:none',r);
let a=null,b=null;const px=v=>v+'px';
const end=v=>{removeEventListener('keydown',key,true);h.remove();requestAnimationFrame(()=>requestAnimationFrame(()=>done(v)))};
const key=e=>{e.stopImmediatePropagation();e.preventDefault();if(e.key==='Escape')end(null)};
const at=e=>[Math.min(innerWidth,Math.max(0,e.clientX)),Math.min(innerHeight,Math.max(0,e.clientY))];
const show=()=>{const x=Math.min(a[0],b[0]),y=Math.min(a[1],b[1]),w=Math.abs(a[0]-b[0]),t=Math.abs(a[1]-b[1]);Object.assign(box.style,{left:px(x),top:px(y),width:px(w),height:px(t),outline:'1.5px solid #fff'});
tip.style.display='none';size.style.display='block';size.textContent=Math.round(w*devicePixelRatio)+' \u00d7 '+Math.round(t*devicePixelRatio);size.style.left=px(Math.min(x,innerWidth-90));size.style.top=px(y+t+34>innerHeight?y+t-30:y+t+8);return[x,y,w,t]};
h.addEventListener('lumen-end',()=>end(null));h.addEventListener('contextmenu',e=>{e.preventDefault();end(null)});
h.addEventListener('pointerdown',e=>{if(e.button)return;a=b=at(e);h.setPointerCapture(e.pointerId)});
h.addEventListener('pointermove',e=>{if(a){b=at(e);show()}});
h.addEventListener('pointerup',e=>{if(!a||e.button)return;b=at(e);const v=show();a=null;if(v[2]>4&&v[3]>4)end([v[0]+scrollX,v[1]+scrollY,v[2],v[3]])});
addEventListener('keydown',key,true);document.documentElement.append(h);if(h.showPopover)h.showPopover()})})()"#;

pub fn drag(hint: &str) -> String {
    DRAG.replace("__HINT__", &serde_json::to_string(hint).unwrap_or_else(|_| "''".into()))
}

pub const GIVE_UP: &str = "document.querySelector('[data-lumen-picture]')?.dispatchEvent(new Event('lumen-end'))";

/// The top of the page first: what stays put on screen is drawn where the page is scrolled to. Pictures that wait for a scroll load now.
pub const READY: &str = r#"(async()=>{const at=[scrollX,scrollY],l=[...document.querySelectorAll('img[loading=lazy]')];scrollTo({left:0,top:0,behavior:'instant'});for(const i of l)i.loading='eager';
const t=Date.now(),wait=n=>new Promise(r=>setTimeout(r,n));await wait(150);while(l.some(i=>!i.complete)&&Date.now()-t<3000)await wait(100);return at})()"#;

pub fn back_to(at: [f64; 2]) -> String {
    format!("scrollTo({{left:{},top:{},behavior:'instant'}})", at[0], at[1])
}

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// The part that was dragged out, or nothing: the person gave up.
    Dragged(Option<[f64; 4]>),
    /// The page is at its top. Where it was.
    Top([f64; 2]),
    Size(Option<[f64; 4]>, Value),
    Shot(Result<String, String>),
    Kept(Result<Kept, String>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Kept {
    pub path: PathBuf,
    pub size: u64,
    /// For the clipboard: the file, and the plain pixels when they are not too many.
    pub png: Vec<u8>,
    pub plain: Vec<u8>,
}

/// What to ask DevTools for, one picture after the other, from `Page.getLayoutMetrics`, and how many rows they make.
/// A clip is in the page's pixels times its zoom; what comes back is that times the screen's scale.
pub fn plan(m: &Value, part: Option<[f64; 4]>) -> Option<(Vec<Value>, u32)> {
    let css = &m["cssVisualViewport"];
    let zoom = css["zoom"].as_f64().filter(|z| *z > 0.0).unwrap_or(1.0);
    let clip = |x: f64, y: f64, w: f64, h: f64, more: bool| json!({"format": "png", "captureBeyondViewport": more, "clip": {"x": x, "y": y, "width": w, "height": h, "scale": 1}});
    if let Some(p) = part {
        let [x, y, w, h] = p.map(|v| v * zoom);
        return Some((vec![clip(x, y, w, h, false)], 0));
    }
    let scale = m["visualViewport"]["clientWidth"].as_f64()? / css["clientWidth"].as_f64().filter(|w| *w > 0.0)? / zoom;
    let page = &m["cssContentSize"];
    let (w, h) = (page["width"].as_f64()? * zoom, (page["height"].as_f64()? * zoom).min(TALLEST / scale));
    let slice = SLICE / scale;
    let n = ((h / slice) - 0.001).ceil().max(1.0) as u32;
    let parts = (0..n).map(|k| k as f64 * slice).map(|y| clip(0.0, y, w, slice.min(h - y), true)).collect();
    Some((parts, (h * scale).round() as u32))
}

/// A file name out of a page's title.
pub fn name(title: &str) -> String {
    let clean: String = title.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { ' ' } else { c }).collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let short: String = clean.chars().take(80).collect();
    let short = short.trim_matches(|c| c == ' ' || c == '.');
    format!("{}.png", if short.is_empty() { "Picture" } else { short })
}

fn bytes(b64: &str) -> Result<Vec<u8>, String> {
    base64::engine::general_purpose::STANDARD.decode(b64).map_err(|e| e.to_string())
}

/// Off the UI thread. One picture is kept as it came; slices become one file, a slice in memory at a time.
pub fn keep(slices: Receiver<String>, rows: u32, dir: &Path, name: &str) -> Result<Kept, String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let path = crate::store::free_name(dir, name);
    let first = bytes(&slices.recv().map_err(|_| "nothing came")?)?;
    if rows as f64 <= SLICE {
        std::fs::write(&path, &first).map_err(|e| e.to_string())?;
        let plain = plain(&first).unwrap_or_default();
        return Ok(Kept { path, size: first.len() as u64, png: first, plain });
    }
    let tmp = path.with_extension("png.part");
    let done = join(first, slices, rows, &tmp).and_then(|_| std::fs::rename(&tmp, &path).map_err(|e| e.to_string()));
    if let Err(e) = done {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    let size = std::fs::metadata(&path).map_or(0, |m| m.len());
    Ok(Kept { path, size, png: Vec::new(), plain: Vec::new() })
}

fn factory() -> windows::core::Result<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

fn pixels(wic: &IWICImagingFactory, png: &[u8]) -> windows::core::Result<(IWICBitmapSource, u32, u32)> {
    use windows::core::Interface as _;
    unsafe {
        let stream = wic.CreateStream()?;
        stream.InitializeFromMemory(png)?;
        let frame = wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let conv = wic.CreateFormatConverter()?;
        conv.Initialize(&frame, &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut)?;
        let (mut w, mut h) = (0, 0);
        conv.GetSize(&mut w, &mut h)?;
        Ok((conv.cast()?, w, h))
    }
}

fn join(first: Vec<u8>, slices: Receiver<String>, rows: u32, to: &Path) -> Result<(), String> {
    let run = || -> windows::core::Result<Result<(), String>> {
        unsafe {
            let wic = factory()?;
            let out = wic.CreateStream()?;
            out.InitializeFromFilename(&HSTRING::from(to.as_os_str()), GENERIC_WRITE.0)?;
            let enc = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
            enc.Initialize(&out, WICBitmapEncoderNoCache)?;
            let mut frame = None;
            enc.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
            let Some(frame) = frame else { return Ok(Err("no frame".into())) };
            frame.Initialize(None)?;
            let (mut left, mut line, mut wide) = (rows, Vec::new(), 0u32);
            let mut next = Some(first.clone());
            while let Some(png) = next.take() {
                let (src, w, h) = pixels(&wic, &png)?;
                if wide == 0 {
                    wide = w;
                    frame.SetSize(w, rows)?;
                    let mut f = GUID_WICPixelFormat32bppBGRA;
                    frame.SetPixelFormat(&mut f)?;
                }
                if w != wide {
                    return Ok(Err("the page changed its width".into()));
                }
                let stride = w * 4;
                let take = h.min(left);
                let mut buf = vec![0u8; (stride * take) as usize];
                let rect = windows::Win32::Graphics::Imaging::WICRect { X: 0, Y: 0, Width: w as i32, Height: take as i32 };
                src.CopyPixels(&rect, stride, &mut buf)?;
                frame.WritePixels(take, stride, &buf)?;
                left -= take;
                line = buf[buf.len() - stride as usize..].to_vec();
                if left > 0
                    && let Ok(b64) = slices.recv()
                {
                    match bytes(&b64) {
                        Ok(b) => next = Some(b),
                        Err(e) => return Ok(Err(e)),
                    }
                }
            }
            // Rounding may leave a row or two. More is a picture that stopped half way.
            if left > 4 {
                return Ok(Err("the page did not hold still".into()));
            }
            for _ in 0..left {
                frame.WritePixels(1, line.len() as u32, &line)?;
            }
            frame.Commit()?;
            enc.Commit()?;
            Ok(Ok(()))
        }
    };
    run().map_err(|e| e.message()).and_then(|r| r)
}

/// `CF_DIB`: a header and the rows, last one first. For the programs that take no PNG.
fn plain(png: &[u8]) -> Option<Vec<u8>> {
    use windows::Win32::Graphics::Gdi::BITMAPINFOHEADER;
    let (src, w, h) = pixels(&factory().ok()?, png).ok()?;
    if w.checked_mul(h)? > PLAIN_PIXELS {
        return None;
    }
    let stride = (w * 4) as usize;
    let mut buf = vec![0u8; stride * h as usize];
    unsafe { src.CopyPixels(std::ptr::null(), stride as u32, &mut buf) }.ok()?;
    let head = BITMAPINFOHEADER { biSize: 40, biWidth: w as i32, biHeight: h as i32, biPlanes: 1, biBitCount: 32, biSizeImage: buf.len() as u32, ..Default::default() };
    let mut out = Vec::with_capacity(40 + buf.len());
    out.extend_from_slice(unsafe { std::slice::from_raw_parts(&head as *const _ as *const u8, 40) });
    for row in buf.chunks_exact(stride).rev() {
        out.extend_from_slice(row);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(zoom: f64, scale: f64, w: f64, h: f64) -> Value {
        json!({"visualViewport": {"clientWidth": 1000.0 * scale}, "cssVisualViewport": {"clientWidth": 1000.0 / zoom, "zoom": zoom}, "cssContentSize": {"width": w, "height": h}})
    }

    #[test]
    fn a_long_page_is_cut_in_slices_that_meet() {
        let (p, rows) = plan(&page(1.0, 1.25, 1000.0, 30_000.0), None).unwrap();
        assert_eq!((p.len(), rows), (5, 37_500));
        let mut y = 0.0;
        for c in &p {
            assert_eq!(c["clip"]["y"].as_f64(), Some(y));
            assert_eq!(c["captureBeyondViewport"], true);
            y += c["clip"]["height"].as_f64().unwrap();
            assert!(c["clip"]["height"].as_f64().unwrap() * 1.25 <= 8000.0);
        }
        assert_eq!(y, 30_000.0);
        assert_eq!(plan(&page(1.0, 1.25, 1000.0, 6400.0), None).unwrap().0.len(), 1);
        assert_eq!(plan(&page(1.0, 1.25, 1000.0, 1e7), None).unwrap().1, 120_000);
    }

    #[test]
    fn a_zoomed_page_is_asked_for_in_zoomed_pixels() {
        let (p, rows) = plan(&page(1.5, 1.25, 1000.0, 2000.0), None).unwrap();
        assert_eq!((p.len(), rows, p[0]["clip"]["width"].as_f64()), (1, 3750, Some(1500.0)));
        let (p, _) = plan(&page(1.5, 1.25, 1000.0, 2000.0), Some([10.0, 20.0, 30.0, 40.0])).unwrap();
        assert_eq!(p[0]["clip"], json!({"x": 15.0, "y": 30.0, "width": 45.0, "height": 60.0, "scale": 1}));
        assert!(plan(&json!({}), None).is_none());
    }

    #[test]
    fn a_title_becomes_a_name_windows_takes() {
        assert_eq!(name("What: is \"this\"? a/b"), "What is this a b.png");
        assert_eq!(name(" ... "), "Picture.png");
        assert_eq!(name(&"é".repeat(200)).chars().count(), 84);
    }

    #[test]
    fn slices_become_one_picture() {
        let dir = std::env::temp_dir().join(format!("lumen-pic-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        // 1x1, red and green.
        let one = |c: &str| format!("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nG{c}AAAAASUVORK5CYII=").replace("AAAAASUVORK5CYII=", "AAAABJRU5ErkJggg==");
        let (red, green) = (one("P4z8DwHwAFAAH/iZk9HQ"), one("NgaGD4DwAChAGA+gVWHQ"));
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(green.clone()).unwrap();
        drop(tx);
        let to = dir.join("two.png");
        join(bytes(&red).unwrap(), rx, 2, &to).unwrap();
        let png = std::fs::read(&to).unwrap();
        let dib = plain(&png).unwrap();
        assert_eq!(dib.len(), 40 + 8);
        assert_eq!((i32::from_le_bytes(dib[4..8].try_into().unwrap()), i32::from_le_bytes(dib[8..12].try_into().unwrap())), (1, 2));
        assert_eq!(&dib[40..48], &[&plain(&bytes(&green).unwrap()).unwrap()[40..], &plain(&bytes(&red).unwrap()).unwrap()[40..]].concat()[..]);
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        drop(tx);
        assert!(join(bytes(&red).unwrap(), rx, 90, &to).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
