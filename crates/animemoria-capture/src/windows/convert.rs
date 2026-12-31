use std::mem::ManuallyDrop;

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_CPU_ACCESS_READ, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE, D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING,
    D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE, D3D11_VIDEO_PROCESSOR_CONTENT_DESC,
    D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC, D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC,
    D3D11_VIDEO_PROCESSOR_STREAM, D3D11_VIDEO_USAGE_PLAYBACK_NORMAL,
    D3D11_VPIV_DIMENSION_TEXTURE2D, D3D11_VPOV_DIMENSION_TEXTURE2D, ID3D11Device,
    ID3D11DeviceContext, ID3D11Texture2D, ID3D11VideoContext1, ID3D11VideoDevice,
    ID3D11VideoProcessor, ID3D11VideoProcessorEnumerator, ID3D11VideoProcessorInputView,
    ID3D11VideoProcessorOutputView,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709, DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709,
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_NV12, DXGI_SAMPLE_DESC,
};
use windows::core::Interface;

use super::platform;
use crate::{CaptureError, pack_nv12};

pub struct Nv12Converter {
    size: (u32, u32),
    context: ID3D11DeviceContext,
    video: ID3D11VideoContext1,
    processor: ID3D11VideoProcessor,
    input: ID3D11Texture2D,
    input_view: ID3D11VideoProcessorInputView,
    output: ID3D11Texture2D,
    output_view: ID3D11VideoProcessorOutputView,
    staging: ID3D11Texture2D,
}

struct Pipeline {
    device: ID3D11VideoDevice,
    enumerator: ID3D11VideoProcessorEnumerator,
}

struct Engine {
    pipeline: Pipeline,
    processor: ID3D11VideoProcessor,
    video: ID3D11VideoContext1,
}

struct Textures {
    input: ID3D11Texture2D,
    output: ID3D11Texture2D,
    staging: ID3D11Texture2D,
}

impl Nv12Converter {
    pub fn new(
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        size: (u32, u32),
    ) -> Result<Self, CaptureError> {
        let Engine {
            pipeline,
            processor,
            video,
        } = engine(device, context, size)?;
        let Textures {
            input,
            output,
            staging,
        } = textures(device, size)?;
        Ok(Self {
            size,
            context: context.clone(),
            input_view: input_view(&pipeline, &input)?,
            output_view: output_view(&pipeline, &output)?,
            video,
            processor,
            input,
            output,
            staging,
        })
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    pub fn convert(&self, source: &ID3D11Texture2D) -> Result<Vec<u8>, CaptureError> {
        self.copy_in(source);
        self.blit()?;
        self.read_back()
    }

    #[expect(unsafe_code)]
    fn copy_in(&self, source: &ID3D11Texture2D) {
        let region = windows::Win32::Graphics::Direct3D11::D3D11_BOX {
            left: 0,
            top: 0,
            front: 0,
            right: self.size.0,
            bottom: self.size.1,
            back: 1,
        };
        unsafe {
            self.context
                .CopySubresourceRegion(&self.input, 0, 0, 0, 0, source, 0, Some(&region));
        }
    }

    #[expect(unsafe_code)]
    fn blit(&self) -> Result<(), CaptureError> {
        let mut streams = [D3D11_VIDEO_PROCESSOR_STREAM {
            Enable: true.into(),
            pInputSurface: ManuallyDrop::new(Some(self.input_view.clone())),
            ..Default::default()
        }];
        let result = unsafe {
            self.video
                .VideoProcessorBlt(&self.processor, &self.output_view, 0, &streams)
        };
        unsafe { ManuallyDrop::drop(&mut streams[0].pInputSurface) };
        result.map_err(platform)
    }

    #[expect(unsafe_code)]
    fn read_back(&self) -> Result<Vec<u8>, CaptureError> {
        unsafe { self.context.CopyResource(&self.staging, &self.output) };
        let mapped = Mapped::read(&self.context, &self.staging)?;
        let (width, height) = (self.size.0 as usize, self.size.1 as usize);
        let bytes = mapped.bytes(height + height / 2)?;
        pack_nv12(bytes, mapped.pitch(), width, height).map_err(platform)
    }
}

struct Mapped<'a> {
    context: &'a ID3D11DeviceContext,
    texture: &'a ID3D11Texture2D,
    data: D3D11_MAPPED_SUBRESOURCE,
}

impl<'a> Mapped<'a> {
    #[expect(unsafe_code)]
    fn read(
        context: &'a ID3D11DeviceContext,
        texture: &'a ID3D11Texture2D,
    ) -> Result<Self, CaptureError> {
        let mut data = D3D11_MAPPED_SUBRESOURCE::default();
        unsafe { context.Map(texture, 0, D3D11_MAP_READ, 0, Some(&mut data)) }.map_err(platform)?;
        Ok(Self {
            context,
            texture,
            data,
        })
    }

    fn pitch(&self) -> usize {
        self.data.RowPitch as usize
    }

    #[expect(unsafe_code)]
    fn bytes(&self, rows: usize) -> Result<&[u8], CaptureError> {
        if self.data.pData.is_null() {
            return Err(platform("texture was not mapped"));
        }
        let length = self.pitch() * rows;
        Ok(unsafe { std::slice::from_raw_parts(self.data.pData.cast::<u8>(), length) })
    }
}

impl Drop for Mapped<'_> {
    #[expect(unsafe_code)]
    fn drop(&mut self) {
        unsafe { self.context.Unmap(self.texture, 0) };
    }
}

fn engine(
    device: &ID3D11Device,
    context: &ID3D11DeviceContext,
    size: (u32, u32),
) -> Result<Engine, CaptureError> {
    let pipeline = pipeline(device, size)?;
    let processor = processor(&pipeline)?;
    let video: ID3D11VideoContext1 = context.cast().map_err(platform)?;
    configure(&video, &processor, size);
    Ok(Engine {
        pipeline,
        processor,
        video,
    })
}

fn textures(device: &ID3D11Device, size: (u32, u32)) -> Result<Textures, CaptureError> {
    let target = D3D11_BIND_RENDER_TARGET.0 as u32;
    let gpu = D3D11_USAGE_DEFAULT;
    Ok(Textures {
        input: texture(device, size, DXGI_FORMAT_B8G8R8A8_UNORM, gpu, target)?,
        output: texture(device, size, DXGI_FORMAT_NV12, gpu, target)?,
        staging: texture(device, size, DXGI_FORMAT_NV12, D3D11_USAGE_STAGING, 0)?,
    })
}

#[expect(unsafe_code)]
fn pipeline(device: &ID3D11Device, (width, height): (u32, u32)) -> Result<Pipeline, CaptureError> {
    let content = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
        InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
        InputWidth: width,
        InputHeight: height,
        OutputWidth: width,
        OutputHeight: height,
        Usage: D3D11_VIDEO_USAGE_PLAYBACK_NORMAL,
        ..Default::default()
    };
    let device: ID3D11VideoDevice = device.cast().map_err(platform)?;
    let enumerator =
        unsafe { device.CreateVideoProcessorEnumerator(&content) }.map_err(platform)?;
    Ok(Pipeline { device, enumerator })
}

#[expect(unsafe_code)]
fn processor(pipeline: &Pipeline) -> Result<ID3D11VideoProcessor, CaptureError> {
    unsafe {
        pipeline
            .device
            .CreateVideoProcessor(&pipeline.enumerator, 0)
    }
    .map_err(platform)
}

#[expect(unsafe_code)]
fn configure(
    video: &ID3D11VideoContext1,
    processor: &ID3D11VideoProcessor,
    (width, height): (u32, u32),
) {
    let whole = RECT {
        left: 0,
        top: 0,
        right: width as i32,
        bottom: height as i32,
    };
    unsafe {
        video.VideoProcessorSetStreamColorSpace1(
            processor,
            0,
            DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709,
        );
        video.VideoProcessorSetOutputColorSpace1(
            processor,
            DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709,
        );
        video.VideoProcessorSetStreamAutoProcessingMode(processor, 0, false);
        video.VideoProcessorSetStreamSourceRect(processor, 0, true, Some(&whole));
        video.VideoProcessorSetStreamDestRect(processor, 0, true, Some(&whole));
    }
}

#[expect(unsafe_code)]
fn texture(
    device: &ID3D11Device,
    (width, height): (u32, u32),
    format: DXGI_FORMAT,
    usage: D3D11_USAGE,
    bind: u32,
) -> Result<ID3D11Texture2D, CaptureError> {
    let read = if usage == D3D11_USAGE_STAGING {
        D3D11_CPU_ACCESS_READ.0 as u32
    } else {
        0
    };
    let description = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: usage,
        BindFlags: bind,
        CPUAccessFlags: read,
        MiscFlags: 0,
    };
    let mut texture = None;
    unsafe { device.CreateTexture2D(&description, None, Some(&mut texture)) }.map_err(platform)?;
    texture.ok_or_else(|| platform("texture was not created"))
}

#[expect(unsafe_code)]
fn input_view(
    pipeline: &Pipeline,
    texture: &ID3D11Texture2D,
) -> Result<ID3D11VideoProcessorInputView, CaptureError> {
    let description = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
        ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
        ..Default::default()
    };
    let mut view = None;
    unsafe {
        pipeline.device.CreateVideoProcessorInputView(
            texture,
            &pipeline.enumerator,
            &description,
            Some(&mut view),
        )
    }
    .map_err(platform)?;
    view.ok_or_else(|| platform("input view was not created"))
}

#[expect(unsafe_code)]
fn output_view(
    pipeline: &Pipeline,
    texture: &ID3D11Texture2D,
) -> Result<ID3D11VideoProcessorOutputView, CaptureError> {
    let description = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
        ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
        ..Default::default()
    };
    let mut view = None;
    unsafe {
        pipeline.device.CreateVideoProcessorOutputView(
            texture,
            &pipeline.enumerator,
            &description,
            Some(&mut view),
        )
    }
    .map_err(platform)?;
    view.ok_or_else(|| platform("output view was not created"))
}
