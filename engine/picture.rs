//! What an agent's picture frames, and its pixels as a PNG. No GPU here:
//! capture.rs draws and reads back.
use base64::Engine;
use glam::UVec2;
use iron_document::{
    NodeId,
    composition::{self, Dims},
};

/// Padding around the content, in document px.
const PADDING: f64 = 16.;
/// A picture's longest edge, px: what a vision model reads at full detail.
pub const MAX_EDGE: f64 = 1568.;
/// A 3D picture's size, px: 4:3, and small enough that its PNG stays under
/// the size limit whatever it shows.
pub const VIEW_3D: UVec2 = UVec2::new(800, 600);

/// Resolve once by the same rules for texture demand and picture creation.
pub fn target(
    doc: iron_document::Tree<'_>,
    source: &str,
) -> Result<(NodeId, Option<NodeId>, bool), String> {
    let node = if source.starts_with('#') {
        source.parse::<NodeId>().map_err(|e| e.to_string())?
    } else {
        iron_document::composition::compositions(doc)
            .into_iter()
            .find(|&id| {
                doc.get::<iron_document::facet::Name>(id)
                    .and_then(|n| n.text.constant())
                    .and_then(|v| v.as_str())
                    .is_some_and(|name| name.eq_ignore_ascii_case(source))
            })
            .ok_or_else(|| format!("no composition named {source}"))?
    };
    // A camera node pictures its 3D composition through itself.
    let camera = doc
        .live(node)
        .filter(|n| n.ty.name() == "camera")
        .map(|n| n.id);
    let id = match camera {
        Some(c) => composition::composition_of(doc, c).ok_or("the camera is in no composition")?,
        None => node,
    };
    let three = match doc
        .is_live(id)
        .then(|| composition::dims(doc, id))
        .flatten()
    {
        Some(Dims::Two) if camera.is_none() => false,
        Some(Dims::Three) => true,
        _ => return Err("expected a 2D or 3D composition, or a camera in a 3D one".into()),
    };
    Ok((id, camera, three))
}

/// What a 2D picture frames: a fixed region (composition px) or, when none,
/// its content padded by `PADDING`; at a density, or when none, 1 or less to
/// fit `MAX_EDGE`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Crop {
    pub region: Option<kurbo::Rect>,
    density: Option<f64>,
}
impl Crop {
    /// A request's region and density, checked: a fixed region must fit
    /// `MAX_EDGE` now; content is checked as it is framed.
    pub fn new(region: Option<Vec<f64>>, density: Option<f64>) -> Result<Crop, String> {
        if density.is_some_and(|d| !(d.is_finite() && d > 0.)) {
            return Err("density must be a positive number".into());
        }
        let region = match region.as_deref() {
            None => None,
            Some(&[x0, y0, x1, y1])
                if [x0, y0, x1, y1].iter().all(|v| v.is_finite()) && x0 < x1 && y0 < y1 =>
            {
                Some(kurbo::Rect::new(x0, y0, x1, y1))
            }
            Some(_) => {
                return Err(
                    "region must be [x0, y0, x1, y1], finite, with x0 < x1 and y0 < y1".into(),
                );
            }
        };
        let crop = Crop { region, density };
        if region.is_some() {
            Frame::new(None, crop)?;
        }
        Ok(crop)
    }
    /// What a panel shows now: `transform` maps composition px to its pixels.
    /// Each picture px is one screen px, or less to fit `MAX_EDGE`, unless
    /// `density` says otherwise.
    pub fn panel(
        transform: kurbo::Affine,
        size: [u32; 2],
        density: Option<f64>,
    ) -> Result<Crop, String> {
        let visible = transform.inverse().transform_rect_bbox(kurbo::Rect::new(
            0.,
            0.,
            size[0] as f64,
            size[1] as f64,
        ));
        let fit = MAX_EDGE / visible.width().max(visible.height());
        let density = density.unwrap_or(transform.as_coeffs()[0].min(fit));
        Crop::new(
            Some(vec![visible.x0, visible.y0, visible.x1, visible.y1]),
            Some(density),
        )
    }
}

/// How a 2D picture's pixels map to its composition: the region drawn, at
/// what density, into how many pixels. The renderer draws with
/// [`Frame::affine`], so the metadata an agent gets is the transform the
/// pixels were made with, not an estimate of it.
///
/// Pixel coordinates are continuous, from the picture's top-left corner, x
/// right and y down ("corner"): integer values are pixel edges, so column
/// `i`, row `j` covers `[i, i+1) × [j, j+1)` and its centre is
/// `[i + 0.5, j + 0.5]`. A composition point `p` is at pixel
/// `(p - origin) × density`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    /// The painted content's bounds, composition px; none when it paints
    /// nothing (the region is then a 100 px square at the origin).
    content: Option<kurbo::Rect>,
    /// What the picture is framed on: the requested region, or the content
    /// padded. Its top-left corner is pixel `[0, 0]`.
    region: kurbo::Rect,
    /// Picture px per composition px: as requested, or 1 or less to fit `MAX_EDGE`.
    density: f64,
    /// The picture's width and height, px: the region's, rounded up.
    pub size: UVec2,
}
impl Frame {
    /// Frame `content` (composition px) as `crop` asks; an error when the
    /// picture would exceed `MAX_EDGE`.
    pub fn new(content: Option<kurbo::Rect>, crop: Crop) -> Result<Frame, String> {
        let region = crop.region.unwrap_or_else(|| {
            content
                .unwrap_or(kurbo::Rect::new(0., 0., 100., 100.))
                .inflate(PADDING, PADDING)
        });
        let density = crop
            .density
            .unwrap_or((MAX_EDGE / region.width().max(region.height())).min(1.));
        // Whole pixels, forgiving the rounding of a density that just fits.
        let edge = |len: f64| (len * density - 1e-9).ceil().max(1.);
        let (w, h) = (edge(region.width()), edge(region.height()));
        if w > MAX_EDGE || h > MAX_EDGE {
            return Err(format!(
                "the picture would be {w}×{h} px, over {MAX_EDGE} px a side: crop a smaller region or lower density"
            ));
        }
        Ok(Frame {
            content,
            region,
            density,
            size: UVec2::new(w as u32, h as u32),
        })
    }
    /// Composition px to picture px.
    pub fn affine(&self) -> kurbo::Affine {
        kurbo::Affine::scale(self.density)
            * kurbo::Affine::translate(-self.region.origin().to_vec2())
    }
    /// What the whole picture covers, composition px: from the region's
    /// top-left corner, the picture's size over the density (a little past the
    /// region where its size was rounded up).
    fn bounds(&self) -> kurbo::Rect {
        let o = self.region.origin();
        kurbo::Rect::new(
            o.x,
            o.y,
            o.x + self.size.x as f64 / self.density,
            o.y + self.size.y as f64 / self.density,
        )
    }
    pub fn json(&self, composition: NodeId) -> serde_json::Value {
        let rect = |r: kurbo::Rect| [r.x0, r.y0, r.x1, r.y1];
        serde_json::json!({
            "dims": "2d", "composition": composition.to_string(), "pixel": "corner",
            "size": [self.size.x, self.size.y], "density": self.density,
            "origin": [self.region.x0, self.region.y0], "bounds": rect(self.bounds()),
            "region": rect(self.region), "content": self.content.map(rect),
        })
    }
}

/// What a picture's pixels hold, measured while they are flattened: whether
/// every pixel shows one colour, the top-left pixel's colour as encoded, the
/// share of pixels the texture left fully transparent, the share that differ
/// from the top-left pixel, and the box (pixel corners) those cover. It says
/// what was drawn, not why: a uniform picture may be blank or one fill.
#[derive(Debug, Default, PartialEq)]
pub struct Pixels {
    total: u64,
    corner: [u8; 3],
    transparent: u64,
    differ: u64,
    bounds: Option<[u32; 4]>,
}
impl Pixels {
    fn add(&mut self, x: u32, y: u32, alpha: u8, rgb: [u8; 3]) {
        if self.total == 0 {
            self.corner = rgb;
        }
        self.total += 1;
        self.transparent += (alpha == 0) as u64;
        if rgb != self.corner {
            self.differ += 1;
            let b = self.bounds.get_or_insert([x, y, x + 1, y + 1]);
            *b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
        }
    }
    pub fn json(&self) -> serde_json::Value {
        let share = |n: u64| n as f64 / self.total.max(1) as f64;
        serde_json::json!({"uniform": self.differ == 0, "corner": self.corner, "transparent": share(self.transparent),
            "differs": share(self.differ), "differsBounds": self.bounds})
    }
}

/// The picture as a PNG, flattened onto `background` (the page colour,
/// sRGB bytes): what a person sees behind the content in that theme.
pub fn encode(
    data: &[u8],
    size: UVec2,
    stride: usize,
    premultiplied: bool,
    background: [u8; 3],
) -> Result<(String, Pixels), String> {
    let width = size.x as usize * 4;
    if stride < width || data.len() < stride * size.y as usize {
        return Err("incomplete GPU picture".into());
    }
    let mut pixels = Vec::with_capacity(width * size.y as usize);
    let mut stats = Pixels::default();
    for (y, row) in data.chunks(stride).take(size.y as usize).enumerate() {
        for (x, p) in row[..width].chunks_exact(4).enumerate() {
            // Flattened onto the page colour. Both textures hold sRGB-encoded
            // bytes (`Rgba8Unorm` from a 2D target, `Rgba8UnormSrgb` from a camera).
            let alpha = p[3] as u16;
            let flat = |c: u8, bg: u8| {
                let under = ((bg as u16 * (255 - alpha) + 127) / 255) as u8;
                if premultiplied {
                    c.saturating_add(under)
                } else {
                    (((c as u16 * alpha + 127) / 255) as u8).saturating_add(under)
                }
            };
            let rgb = [
                flat(p[0], background[0]),
                flat(p[1], background[1]),
                flat(p[2], background[2]),
            ];
            stats.add(x as u32, y as u32, p[3], rgb);
            pixels.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
        }
    }
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, size.x, size.y);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer
            .write_image_data(&pixels)
            .map_err(|e| e.to_string())?;
    }
    if bytes.len() > 2_100_000 {
        return Err("picture too large; reduce composition detail".into());
    }
    Ok((
        base64::engine::general_purpose::STANDARD.encode(bytes),
        stats,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(b64: &str) -> (u32, u32, Vec<u8>) {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
            .read_info()
            .unwrap();
        let mut buf = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut buf).unwrap();
        buf.truncate(info.buffer_size());
        (info.width, info.height, buf)
    }

    #[test]
    fn encode_skips_row_padding_and_flattens_premultiplied_pixels_onto_white() {
        // 2×2 in a texture whose rows are padded to 256 bytes (wgpu's copy
        // alignment) and wider than the picture (a bucketed target).
        let stride = 256;
        let mut data = vec![0xAB; stride * 3];
        let px = |data: &mut Vec<u8>, x: usize, y: usize, p: [u8; 4]| {
            data[y * stride + x * 4..][..4].copy_from_slice(&p)
        };
        px(&mut data, 0, 0, [0, 0, 0, 0]); // transparent → white
        px(&mut data, 1, 0, [128, 0, 0, 128]); // half red, premultiplied
        px(&mut data, 0, 1, [10, 20, 30, 255]); // opaque, unchanged
        px(&mut data, 1, 1, [0, 0, 0, 255]); // opaque black
        let (w, h, pixels) = decode(
            &encode(&data, UVec2::new(2, 2), stride, true, [255; 3])
                .unwrap()
                .0,
        );
        assert_eq!((w, h), (2, 2));
        assert_eq!(
            pixels,
            [
                255, 255, 255, 255, 255, 127, 127, 255, 10, 20, 30, 255, 0, 0, 0, 255
            ]
        );
    }

    #[test]
    fn encode_flattens_onto_the_page_colour_in_dark() {
        // A dark page: a transparent pixel is the page, half white over it is between.
        let data = [0, 0, 0, 0, 128, 128, 128, 128, 240, 239, 236, 255];
        let (_, _, pixels) = decode(
            &encode(&data, UVec2::new(3, 1), 12, true, [0x12, 0x13, 0x14])
                .unwrap()
                .0,
        );
        assert_eq!(
            pixels,
            [
                0x12, 0x13, 0x14, 255, 137, 137, 138, 255, 240, 239, 236, 255
            ]
        );
    }

    #[test]
    fn encode_rejects_short_or_misaligned_readback() {
        assert!(encode(&[0; 8], UVec2::new(2, 2), 8, true, [255; 3]).is_err());
        assert!(encode(&[0; 64], UVec2::new(4, 1), 8, true, [255; 3]).is_err());
    }

    #[test]
    fn encode_flattens_straight_camera_pixels_onto_white() {
        let data = [255, 0, 0, 128, 10, 20, 30, 255, 0, 0, 0, 0];
        let (_, _, pixels) = decode(
            &encode(&data, UVec2::new(3, 1), 12, false, [255; 3])
                .unwrap()
                .0,
        );
        assert_eq!(
            pixels,
            [255, 127, 127, 255, 10, 20, 30, 255, 255, 255, 255, 255]
        );
    }

    #[test]
    fn pixels_report_uniform_transparent_filled_and_varied_pictures() {
        // 3×2 in rows padded to 256 bytes; the padding never counts.
        let stride = 256;
        let picture = |fill: [u8; 4], marks: &[(usize, usize, [u8; 4])]| {
            let mut data = vec![0x5A; stride * 2];
            for y in 0..2 {
                for x in 0..3 {
                    data[y * stride + x * 4..][..4].copy_from_slice(&fill);
                }
            }
            for &(x, y, p) in marks {
                data[y * stride + x * 4..][..4].copy_from_slice(&p);
            }
            let (png, pixels) = encode(&data, UVec2::new(3, 2), stride, true, [255; 3]).unwrap();
            (decode(&png).2, pixels.json())
        };
        // Nothing drawn: uniform white, all transparent.
        let (_, blank) = picture([0; 4], &[]);
        assert_eq!(
            blank,
            serde_json::json!({"uniform": true, "corner": [255, 255, 255], "transparent": 1.0, "differs": 0.0, "differsBounds": null})
        );
        // One opaque fill is uniform too, but nothing is transparent.
        let (_, filled) = picture([10, 20, 30, 255], &[]);
        assert_eq!(
            (
                &filled["uniform"],
                &filled["corner"],
                &filled["transparent"]
            ),
            (&true.into(), &serde_json::json!([10, 20, 30]), &0.0.into())
        );
        // Two marks on a transparent ground: their box, in pixel corners.
        let (png, varied) = picture([0; 4], &[(1, 0, [0, 0, 0, 255]), (2, 1, [128, 0, 0, 128])]);
        assert_eq!(
            varied,
            serde_json::json!({"uniform": false, "corner": [255, 255, 255], "transparent": 4. / 6., "differs": 2. / 6., "differsBounds": [1, 0, 3, 2]})
        );
        // The image is what it was without the measurement.
        assert_eq!(
            png,
            [
                255, 255, 255, 255, 0, 0, 0, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
                255, 255, 255, 127, 127, 255
            ]
        );
        // A transparent pixel that flattens like its neighbours does not differ.
        let (_, same) = picture([255, 255, 255, 255], &[(0, 1, [0; 4])]);
        assert_eq!(
            (&same["uniform"], &same["transparent"]),
            (&true.into(), &(1. / 6.).into())
        );
    }

    /// The `frame` an agent reads, back as numbers: pixel → composition and
    /// composition → pixel by its documented formula.
    fn read_frame(
        json: &serde_json::Value,
    ) -> (
        impl Fn(kurbo::Point) -> kurbo::Point + use<>,
        impl Fn(kurbo::Point) -> kurbo::Point + use<>,
    ) {
        let json: serde_json::Value = serde_json::from_str(&json.to_string()).unwrap();
        let n = |v: &serde_json::Value| v.as_f64().unwrap();
        let (ox, oy, d) = (
            n(&json["origin"][0]),
            n(&json["origin"][1]),
            n(&json["density"]),
        );
        (
            move |p: kurbo::Point| kurbo::Point::new(ox + p.x / d, oy + p.y / d),
            move |c: kurbo::Point| kurbo::Point::new((c.x - ox) * d, (c.y - oy) * d),
        )
    }

    #[test]
    fn frame_maps_pixels_by_the_transform_the_picture_is_drawn_with() {
        let id: NodeId = "#7".parse().unwrap();
        // Small and large (shrunk to fit), at the origin, far off it, negative
        // and fractional.
        let contents = [
            kurbo::Rect::new(0., 0., 300., 200.),
            kurbo::Rect::new(-412.25, 87.5, -12.75, 391.),
            kurbo::Rect::new(1234.5, -987.25, 1834.5, -587.25),
            kurbo::Rect::new(-2000., -500., 3000., 700.),
            kurbo::Rect::new(10.3, 20.7, 4010.3, 9020.7),
        ];
        for content in contents {
            let frame = Frame::new(Some(content), Crop::default()).unwrap();
            let json = frame.json(id);
            let (to_comp, to_pixel) = read_frame(&json);
            // The renderer's transform, composition px → texture px.
            let drawn = frame.affine();
            assert_eq!(json["pixel"], "corner");
            assert_eq!(json["dims"], "2d");
            assert_eq!(json["composition"], "#7");
            assert_eq!(
                json["size"],
                serde_json::json!([frame.size.x, frame.size.y])
            );
            assert!(frame.size.x as f64 <= MAX_EDGE && frame.size.y as f64 <= MAX_EDGE);
            let big = content.width().max(content.height()) + 2. * PADDING > MAX_EDGE;
            assert_eq!(frame.density < 1., big, "{content:?}");
            // The region's corner is pixel [0, 0]; the content lies inside the picture.
            assert!((drawn * frame.region.origin()).distance(kurbo::Point::ZERO) < 1e-9);
            for corner in [content.origin(), kurbo::Point::new(content.x1, content.y1)] {
                let p = to_pixel(corner);
                assert!(
                    p.x >= 0.
                        && p.y >= 0.
                        && p.x <= frame.size.x as f64
                        && p.y <= frame.size.y as f64,
                    "{content:?} {p:?}"
                );
            }
            // Agree with the renderer and round-trip, at pixel corners and centres.
            for (i, j) in [
                (0., 0.),
                (0.5, 0.5),
                (17., 3.5),
                (frame.size.x as f64 - 0.5, frame.size.y as f64 - 0.5),
                (frame.size.x as f64, frame.size.y as f64),
            ] {
                let pixel = kurbo::Point::new(i, j);
                let comp = to_comp(pixel);
                assert!(
                    (drawn * comp).distance(pixel) < 1e-6,
                    "{content:?} {pixel:?}"
                );
                assert!(to_pixel(comp).distance(pixel) < 1e-6);
                assert!(to_comp(to_pixel(comp)).distance(comp) < 1e-6);
            }
            // `bounds` is what the whole picture covers: its far corner is the picture's.
            let b = &json["bounds"];
            let far = to_pixel(kurbo::Point::new(
                b[2].as_f64().unwrap(),
                b[3].as_f64().unwrap(),
            ));
            assert!(
                far.distance(kurbo::Point::new(frame.size.x as f64, frame.size.y as f64)) < 1e-6
            );
            assert_eq!(
                json["content"],
                serde_json::json!([content.x0, content.y0, content.x1, content.y1])
            );
        }
    }

    #[test]
    fn frame_at_one_to_one_puts_each_composition_pixel_on_one_picture_pixel() {
        let id: NodeId = "#3".parse().unwrap();
        let frame = Frame::new(
            Some(kurbo::Rect::new(40., 60., 140., 110.)),
            Crop::default(),
        )
        .unwrap();
        assert_eq!(frame.density, 1.);
        assert_eq!(frame.size, UVec2::new(132, 82));
        let (to_comp, _) = read_frame(&frame.json(id));
        // Pixel column 0's centre is half a px inside the padded region.
        assert_eq!(
            to_comp(kurbo::Point::new(0.5, 0.5)),
            kurbo::Point::new(24.5, 44.5)
        );
        assert_eq!(
            to_comp(kurbo::Point::new(16., 16.)),
            kurbo::Point::new(40., 60.)
        );
    }

    #[test]
    fn empty_frame_says_it_has_no_content() {
        let frame = Frame::new(None, Crop::default()).unwrap();
        let json = frame.json("#1".parse().unwrap());
        assert!(json["content"].is_null());
        assert_eq!(json["origin"], serde_json::json!([-PADDING, -PADDING]));
        assert_eq!(json["size"], serde_json::json!([132, 132]));
    }

    #[test]
    fn a_region_is_framed_exactly_at_its_density() {
        let id: NodeId = "#4".parse().unwrap();
        let content = Some(kurbo::Rect::new(-50., -50., 900., 900.));
        for density in [1., 2., 0.5, 3.25] {
            let crop = Crop::new(Some(vec![-10.5, 20.25, 89.5, 70.25]), Some(density)).unwrap();
            let frame = Frame::new(content, crop).unwrap();
            let json = frame.json(id);
            assert_eq!(
                json["region"],
                serde_json::json!([-10.5, 20.25, 89.5, 70.25])
            );
            assert_eq!(json["origin"], serde_json::json!([-10.5, 20.25]));
            assert_eq!(json["density"], density);
            assert_eq!(
                frame.size,
                UVec2::new(
                    (100. * density).ceil() as u32,
                    (50. * density).ceil() as u32
                )
            );
            // Content outside the region is still reported, not framed on.
            assert_eq!(json["content"], serde_json::json!([-50., -50., 900., 900.]));
            let (to_comp, to_pixel) = read_frame(&json);
            let drawn = frame.affine();
            for pixel in [
                kurbo::Point::new(0., 0.),
                kurbo::Point::new(0.5, 0.5),
                kurbo::Point::new(33., 7.5),
            ] {
                assert!((drawn * to_comp(pixel)).distance(pixel) < 1e-9);
                assert!(to_pixel(to_comp(pixel)).distance(pixel) < 1e-9);
            }
        }
        // No density: 1, or less to fit.
        assert_eq!(
            Frame::new(None, Crop::new(Some(vec![0., 0., 40., 30.]), None).unwrap())
                .unwrap()
                .size,
            UVec2::new(40, 30)
        );
        let wide = Frame::new(
            None,
            Crop::new(Some(vec![0., 0., 4000., 100.]), None).unwrap(),
        )
        .unwrap();
        assert_eq!(
            (wide.density, wide.size),
            (MAX_EDGE / 4000., UVec2::new(1568, 40))
        );
    }

    #[test]
    fn invalid_or_oversize_requests_are_refused() {
        for region in [
            vec![0., 0., 10.],
            vec![0., 0., 10., 10., 5.],
            vec![10., 0., 0., 10.],
            vec![0., 5., 10., 5.],
            vec![0., 0., f64::NAN, 10.],
            vec![0., 0., f64::INFINITY, 10.],
        ] {
            assert!(Crop::new(Some(region.clone()), None).is_err(), "{region:?}");
        }
        for density in [0., -1., f64::NAN, f64::INFINITY] {
            assert!(Crop::new(None, Some(density)).is_err(), "{density}");
        }
        // 1568 px a side is allowed; one more is not.
        assert!(Crop::new(Some(vec![0., 0., 784., 100.]), Some(2.)).is_ok());
        assert!(
            Crop::new(Some(vec![0., 0., 784.5, 100.]), Some(2.))
                .unwrap_err()
                .contains("1568")
        );
        // Content at a fixed density is checked as it is framed.
        let crop = Crop::new(None, Some(4.)).unwrap();
        assert!(Frame::new(Some(kurbo::Rect::new(0., 0., 100., 100.)), crop).is_ok());
        assert!(Frame::new(Some(kurbo::Rect::new(0., 0., 1000., 100.)), crop).is_err());
    }

    #[test]
    fn a_panel_is_framed_pixel_for_screen_pixel_at_1x_and_2x() {
        let id: NodeId = "#1".parse().unwrap();
        for dpr in [1., 2.] {
            let transform = kurbo::Affine::translate((-120.4 * dpr, 37.6 * dpr))
                * kurbo::Affine::scale(1.25 * dpr);
            let size = [600 * dpr as u32, 400 * dpr as u32];
            let frame = Frame::new(None, Crop::panel(transform, size, None).unwrap()).unwrap();
            assert_eq!(frame.density, 1.25 * dpr);
            assert_eq!(frame.size, UVec2::from(size));
            for p in [
                kurbo::Point::new(0., 0.),
                kurbo::Point::new(13.5, -7.25),
                kurbo::Point::new(400., 250.),
            ] {
                assert!(
                    (frame.affine() * p).distance(transform * p) < 1e-6,
                    "{dpr} {p:?}"
                );
            }
            let (to_comp, _) = read_frame(&frame.json(id));
            let far =
                transform * to_comp(kurbo::Point::new(frame.size.x as f64, frame.size.y as f64));
            assert!(far.distance(kurbo::Point::new(size[0] as f64, size[1] as f64)) < 1e-6);
            let half = Frame::new(None, Crop::panel(transform, size, Some(0.5)).unwrap()).unwrap();
            assert_eq!(
                (half.region, half.size),
                (frame.region, UVec2::new(240, 160))
            );
        }
        let (big, size) = (kurbo::Affine::scale(4.), [2400, 1600]);
        assert_eq!(
            Frame::new(None, Crop::panel(big, size, None).unwrap())
                .unwrap()
                .size
                .x,
            1568
        );
        assert!(Crop::panel(big, size, Some(4.)).is_err());
    }

    #[test]
    fn targets_are_named_pages_ids_and_3d_cameras() {
        use iron_document::{Actor, Store, TransactionInput, edit};
        let mut store = Store::new();
        let plan = edit::plan_intents(&store, &serde_json::json!([
            { "op": "create", "type": "composition", "id": "$f", "props": { "name": "flat", "dims": "2d" } },
            { "op": "create", "type": "composition", "id": "$w", "props": { "name": "world", "dims": "3d" } },
        ])).unwrap();
        store
            .apply(TransactionInput {
                label: "t".into(),
                actor: Actor::Model,
                ts: 0,
                idempotency_key: None,
                ops: plan.ops,
                exact: false,
            })
            .unwrap();
        let (flat, world) = (plan.aliases["$f"], plan.aliases["$w"]);
        assert_eq!(target(store.tree(), "Flat"), Ok((flat, None, false)));
        assert_eq!(
            target(store.tree(), &world.to_string()),
            Ok((world, None, true))
        );
        assert!(target(store.tree(), "missing").is_err());
    }
}
