use crate::field::*;
use wgpu::*;
pub const FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;
pub struct Gpu {
    pub device: Device,
    pub queue: Queue,
    pub view: TextureView,
    pub info: AdapterInfo,
}
const FEATURES: Features =
    Features::TIMESTAMP_QUERY.union(Features::TIMESTAMP_QUERY_INSIDE_ENCODERS);
impl Gpu {
    pub async fn new() -> Self {
        Self::with_usage(TextureUsages::empty()).await
    }
    pub async fn with_usage(extra: TextureUsages) -> Self {
        let adapter = Instance::default()
            .request_adapter(&Default::default())
            .await
            .unwrap();
        let (device, queue) = adapter
            .request_device(&DeviceDescriptor {
                required_features: if adapter.features().contains(FEATURES) {
                    FEATURES
                } else {
                    Features::empty()
                },
                ..Default::default()
            })
            .await
            .unwrap();
        let view = texture(&device, 1, extra).create_view(&Default::default());
        Self {
            device,
            queue,
            view,
            info: adapter.get_info(),
        }
    }
    pub fn texture(&self, samples: u32) -> Texture {
        texture(&self.device, samples, TextureUsages::empty())
    }
    pub fn wait(&self, index: Option<SubmissionIndex>) {
        self.device
            .poll(PollType::Wait {
                submission_index: index,
                timeout: None,
            })
            .unwrap();
    }
    fn read(&self, size: u64, copy: impl FnOnce(&mut CommandEncoder, &Buffer)) -> Vec<u8> {
        let buf = self.device.create_buffer(&BufferDescriptor {
            label: None,
            size,
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        copy(&mut encoder, &buf);
        self.queue.submit([encoder.finish()]);
        buf.map_async(MapMode::Read, .., |r| r.unwrap());
        self.wait(None);
        buf.get_mapped_range(..).unwrap().to_vec()
    }
    pub fn pixels(&self) -> Vec<u8> {
        self.read(u64::from(W * H * 4), |e, b| {
            let texture = self.view.texture();
            e.copy_texture_to_buffer(
                texture.as_image_copy(),
                TexelCopyBufferInfo {
                    buffer: b,
                    layout: TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(W * 4),
                        rows_per_image: None,
                    },
                },
                texture.size(),
            );
        })
    }
    pub fn queries(&self, frames: u32) -> Option<QuerySet> {
        self.device.features().contains(FEATURES).then(|| {
            self.device.create_query_set(&QuerySetDescriptor {
                label: None,
                ty: QueryType::Timestamp,
                count: 2 * frames,
            })
        })
    }
    pub fn times(&self, q: &QuerySet) -> Vec<f64> {
        let size = u64::from(q.count()) * 8;
        let values = self.read(size, |e, b| {
            let resolve = self.device.create_buffer(&BufferDescriptor {
                label: None,
                size,
                usage: BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            e.resolve_query_set(q, 0..q.count(), &resolve, 0);
            e.copy_buffer_to_buffer(&resolve, 0, b, 0, size);
        });
        values
            .as_chunks::<16>()
            .0
            .iter()
            .map(|pair| {
                let start = u64::from_ne_bytes(pair[..8].try_into().unwrap());
                let end = u64::from_ne_bytes(pair[8..].try_into().unwrap());
                end.wrapping_sub(start) as f64 * self.queue.get_timestamp_period() as f64 / 1e6
            })
            .collect()
    }
}
fn texture(d: &Device, samples: u32, extra: TextureUsages) -> Texture {
    d.create_texture(&TextureDescriptor {
        label: None,
        size: Extent3d {
            width: W,
            height: H,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: samples,
        dimension: TextureDimension::D2,
        format: FORMAT,
        usage: TextureUsages::RENDER_ATTACHMENT
            | if samples == 1 {
                TextureUsages::COPY_SRC | extra
            } else {
                TextureUsages::empty()
            },
        view_formats: &[],
    })
}
