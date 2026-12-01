//! GPU compute benchmarks over Vulkan (any vendor: NVIDIA's driver, Mesa's
//! AMD/Intel/nouveau drivers, or Mesa's software renderer as a last resort).
//!
//!   fp32  single-precision throughput, GFLOPS (shaders/fp32.comp)
//!   fp64  double-precision throughput, GFLOPS (shaders/fp64.comp)
//!   mem   video-memory copy, GB/s read + written (shaders/copy.comp)
//!
//! libvulkan is loaded at run time, so a PC without it just has no GPU
//! tests. Each figure comes from a dispatch sized to take about `dur`.

use std::ffi::CStr;
use std::time::{Duration, Instant};

use ash::vk;

const FP32_SPV: &[u8] = include_bytes!("shaders/fp32.spv");
const FP64_SPV: &[u8] = include_bytes!("shaders/fp64.spv");
const COPY_SPV: &[u8] = include_bytes!("shaders/copy.spv");
const GROUP: u32 = 256; // local_size_x in every shader

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Test {
    Fp32,
    Fp64,
    Mem,
}

impl Test {
    pub const ALL: [Test; 3] = [Test::Fp32, Test::Fp64, Test::Mem];
    pub fn key(self) -> &'static str {
        match self {
            Test::Fp32 => "fp32",
            Test::Fp64 => "fp64",
            Test::Mem => "mem",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Test::Fp32 => "Compute, single precision",
            Test::Fp64 => "Compute, double precision",
            Test::Mem => "Video memory copy",
        }
    }
    pub fn unit(self) -> &'static str {
        match self {
            Test::Fp32 | Test::Fp64 => "GFLOPS",
            Test::Mem => "GB/s",
        }
    }
}

/// A Vulkan device Fathom can test.
#[derive(Debug, Clone)]
pub struct Gpu {
    pub index: usize,
    pub name: String,
    /// Short stable id for result ids: "nvidia-geforce-rtx-4070".
    pub slug: String,
    pub software: bool,
    pub fp64: bool,
    pub driver: Option<String>,
}

/// Devices to test: real GPUs, or the software renderer when there are none.
pub fn list() -> Vec<Gpu> {
    let Ok(v) = Vk::new() else { return Vec::new() };
    // SAFETY: valid instance; enumerating physical devices has no other preconditions.
    let devs = unsafe { v.instance.enumerate_physical_devices() }.unwrap_or_default();
    let all: Vec<Gpu> = devs
        .iter()
        .enumerate()
        .map(|(index, &pd)| {
            // SAFETY: pd comes from this instance.
            let (props, feats) = unsafe {
                (
                    v.instance.get_physical_device_properties(pd),
                    v.instance.get_physical_device_features(pd),
                )
            };
            // SAFETY: device_name is a NUL-terminated array per the spec.
            let name = unsafe { CStr::from_ptr(props.device_name.as_ptr()) }
                .to_string_lossy()
                .into_owned();
            Gpu {
                index,
                slug: slug(&name),
                software: props.device_type == vk::PhysicalDeviceType::CPU,
                fp64: feats.shader_float64 == vk::TRUE,
                driver: driver_name(&v, pd),
                name,
            }
        })
        .collect();
    if all.iter().any(|g| !g.software) {
        all.into_iter().filter(|g| !g.software).collect()
    } else {
        all
    }
}

fn driver_name(v: &Vk, pd: vk::PhysicalDevice) -> Option<String> {
    let mut drv = vk::PhysicalDeviceDriverProperties::default();
    let mut p2 = vk::PhysicalDeviceProperties2::default().push_next(&mut drv);
    // SAFETY: Vulkan 1.2 core / 1.1 + KHR; we asked for 1.1 and drivers fill what they know.
    unsafe { v.instance.get_physical_device_properties2(pd, &mut p2) };
    // SAFETY: NUL-terminated per the spec (zeroed if unknown).
    let s = unsafe { CStr::from_ptr(drv.driver_name.as_ptr()) }
        .to_string_lossy()
        .into_owned();
    (!s.is_empty()).then_some(s)
}

fn slug(name: &str) -> String {
    let mut s: String = name
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    while s.contains("--") {
        s = s.replace("--", "-");
    }
    s.trim_matches('-')
        .chars()
        .take(32)
        .collect::<String>()
        .trim_end_matches('-')
        .to_string()
}

/// Run one test on GPU `index` for about `dur`.
pub fn run(index: usize, t: Test, dur: Duration) -> Result<f64, String> {
    let v = Vk::new()?;
    // SAFETY: as in list().
    let pd = *unsafe { v.instance.enumerate_physical_devices() }
        .map_err(|e| e.to_string())?
        .get(index)
        .ok_or("GPU not found")?;
    let d = Device::new(&v, pd, t == Test::Fp64)?;
    match t {
        Test::Fp32 | Test::Fp64 => d.flops(
            if t == Test::Fp32 { FP32_SPV } else { FP64_SPV },
            t == Test::Fp64,
            dur,
        ),
        Test::Mem => d.copy_bandwidth(&v, pd, dur),
    }
}

/// Loaded library + instance; destroyed on drop.
struct Vk {
    _entry: ash::Entry,
    instance: ash::Instance,
}

impl Vk {
    fn new() -> Result<Vk, String> {
        // SAFETY: loads libvulkan.so.1 from the system; failure is reported.
        let entry =
            unsafe { ash::Entry::load() }.map_err(|e| format!("Vulkan is not available ({e})"))?;
        let app = vk::ApplicationInfo::default()
            .application_name(c"Fathom")
            .api_version(vk::API_VERSION_1_1);
        let info = vk::InstanceCreateInfo::default().application_info(&app);
        // SAFETY: valid create info; no layers or extensions.
        let instance = unsafe { entry.create_instance(&info, None) }
            .map_err(|e| format!("Vulkan instance: {e}"))?;
        Ok(Vk {
            _entry: entry,
            instance,
        })
    }
}

impl Drop for Vk {
    fn drop(&mut self) {
        // SAFETY: every child object is destroyed before (Device drops first).
        unsafe { self.instance.destroy_instance(None) };
    }
}

/// One logical device with a compute queue and a reusable command buffer.
struct Device {
    dev: ash::Device,
    queue: vk::Queue,
    pool: vk::CommandPool,
    mem_props: vk::PhysicalDeviceMemoryProperties,
}

impl Device {
    fn new(v: &Vk, pd: vk::PhysicalDevice, fp64: bool) -> Result<Device, String> {
        // SAFETY: pd belongs to v.instance.
        let families = unsafe { v.instance.get_physical_device_queue_family_properties(pd) };
        let qf = families
            .iter()
            .position(|f| f.queue_flags.contains(vk::QueueFlags::COMPUTE))
            .ok_or("no compute queue")? as u32;
        let prio = [1.0f32];
        let qinfo = [vk::DeviceQueueCreateInfo::default()
            .queue_family_index(qf)
            .queue_priorities(&prio)];
        let feats = vk::PhysicalDeviceFeatures {
            shader_float64: if fp64 { vk::TRUE } else { vk::FALSE },
            ..Default::default()
        };
        let info = vk::DeviceCreateInfo::default()
            .queue_create_infos(&qinfo)
            .enabled_features(&feats);
        // SAFETY: valid create info for this physical device.
        let dev = unsafe { v.instance.create_device(pd, &info, None) }
            .map_err(|e| format!("Vulkan device: {e}"))?;
        // SAFETY: the queue family/index exist (requested above).
        let queue = unsafe { dev.get_device_queue(qf, 0) };
        let pinfo = vk::CommandPoolCreateInfo::default()
            .queue_family_index(qf)
            .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER);
        // SAFETY: valid device and create info.
        let pool = unsafe { dev.create_command_pool(&pinfo, None) }.map_err(|e| e.to_string())?;
        // SAFETY: pd is valid.
        let mem_props = unsafe { v.instance.get_physical_device_memory_properties(pd) };
        Ok(Device {
            dev,
            queue,
            pool,
            mem_props,
        })
    }

    /// A storage buffer in device-local memory.
    fn buffer(&self, bytes: u64) -> Result<(vk::Buffer, vk::DeviceMemory), String> {
        self.buffer_with(bytes, vk::MemoryPropertyFlags::DEVICE_LOCAL)
    }

    /// A storage buffer in memory with `want` properties (any memory if none has them).
    fn buffer_with(
        &self,
        bytes: u64,
        want: vk::MemoryPropertyFlags,
    ) -> Result<(vk::Buffer, vk::DeviceMemory), String> {
        let info = vk::BufferCreateInfo::default()
            .size(bytes)
            .usage(vk::BufferUsageFlags::STORAGE_BUFFER);
        // SAFETY: valid create info.
        let buf = unsafe { self.dev.create_buffer(&info, None) }.map_err(|e| e.to_string())?;
        // SAFETY: buf is ours.
        let req = unsafe { self.dev.get_buffer_memory_requirements(buf) };
        let mt = (0..self.mem_props.memory_type_count)
            .find(|&i| {
                req.memory_type_bits & (1 << i) != 0
                    && self.mem_props.memory_types[i as usize]
                        .property_flags
                        .contains(want)
            })
            .or_else(|| {
                // Host access is required for readback; any memory will do otherwise.
                if want.contains(vk::MemoryPropertyFlags::HOST_VISIBLE) {
                    return None;
                }
                (0..self.mem_props.memory_type_count)
                    .find(|&i| req.memory_type_bits & (1 << i) != 0)
            })
            .ok_or("no memory type for the buffer")?;
        let ainfo = vk::MemoryAllocateInfo::default()
            .allocation_size(req.size)
            .memory_type_index(mt);
        // SAFETY: valid allocation info; bound immediately below.
        let mem = unsafe { self.dev.allocate_memory(&ainfo, None) }
            .map_err(|e| format!("video memory: {e}"))?;
        // SAFETY: fresh buffer and memory, offset 0 satisfies alignment.
        unsafe { self.dev.bind_buffer_memory(buf, mem, 0) }.map_err(|e| e.to_string())?;
        Ok((buf, mem))
    }

    /// Compute pipeline over `bindings` storage buffers with 12 bytes of push constants.
    fn pipeline(&self, spv: &[u8], bindings: u32) -> Result<Pipe, String> {
        let words: Vec<u32> = spv
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&c| u32::from_le_bytes(c))
            .collect();
        let sm = vk::ShaderModuleCreateInfo::default().code(&words);
        // SAFETY: valid SPIR-V (checked with spirv-val when built).
        let module =
            unsafe { self.dev.create_shader_module(&sm, None) }.map_err(|e| e.to_string())?;
        let b: Vec<_> = (0..bindings)
            .map(|i| {
                vk::DescriptorSetLayoutBinding::default()
                    .binding(i)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE)
            })
            .collect();
        // SAFETY (this block): plain object creation on a valid device.
        unsafe {
            let dsl = self
                .dev
                .create_descriptor_set_layout(
                    &vk::DescriptorSetLayoutCreateInfo::default().bindings(&b),
                    None,
                )
                .map_err(|e| e.to_string())?;
            let pcr = [vk::PushConstantRange::default()
                .stage_flags(vk::ShaderStageFlags::COMPUTE)
                .size(12)];
            let layouts = [dsl];
            let layout = self
                .dev
                .create_pipeline_layout(
                    &vk::PipelineLayoutCreateInfo::default()
                        .set_layouts(&layouts)
                        .push_constant_ranges(&pcr),
                    None,
                )
                .map_err(|e| e.to_string())?;
            let stage = vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::COMPUTE)
                .module(module)
                .name(c"main");
            let cinfo = [vk::ComputePipelineCreateInfo::default()
                .stage(stage)
                .layout(layout)];
            let pipe = self
                .dev
                .create_compute_pipelines(vk::PipelineCache::null(), &cinfo, None)
                .map_err(|(_, e)| e.to_string())?[0];
            self.dev.destroy_shader_module(module, None);
            let sizes = [vk::DescriptorPoolSize {
                ty: vk::DescriptorType::STORAGE_BUFFER,
                descriptor_count: bindings,
            }];
            let dpool = self
                .dev
                .create_descriptor_pool(
                    &vk::DescriptorPoolCreateInfo::default()
                        .max_sets(1)
                        .pool_sizes(&sizes),
                    None,
                )
                .map_err(|e| e.to_string())?;
            let set = self
                .dev
                .allocate_descriptor_sets(
                    &vk::DescriptorSetAllocateInfo::default()
                        .descriptor_pool(dpool)
                        .set_layouts(&layouts),
                )
                .map_err(|e| e.to_string())?[0];
            Ok(Pipe {
                pipe,
                layout,
                dsl,
                dpool,
                set,
            })
        }
    }

    fn bind(&self, p: &Pipe, bufs: &[vk::Buffer]) {
        let infos: Vec<[vk::DescriptorBufferInfo; 1]> = bufs
            .iter()
            .map(|&b| {
                [vk::DescriptorBufferInfo {
                    buffer: b,
                    offset: 0,
                    range: vk::WHOLE_SIZE,
                }]
            })
            .collect();
        let writes: Vec<_> = infos
            .iter()
            .enumerate()
            .map(|(i, info)| {
                vk::WriteDescriptorSet::default()
                    .dst_set(p.set)
                    .dst_binding(i as u32)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(info)
            })
            .collect();
        // SAFETY: the set and buffers are alive and match the layout.
        unsafe { self.dev.update_descriptor_sets(&writes, &[]) };
    }

    /// Record and run `groups` workgroups `repeat` times; wall time until done.
    fn dispatch(
        &self,
        p: &Pipe,
        groups: u32,
        repeat: u32,
        push: &[u8],
    ) -> Result<Duration, String> {
        // SAFETY (this block): command buffer recorded and submitted on our
        // own queue, then waited on with a fence before anything is freed.
        unsafe {
            let cb = self
                .dev
                .allocate_command_buffers(
                    &vk::CommandBufferAllocateInfo::default()
                        .command_pool(self.pool)
                        .command_buffer_count(1),
                )
                .map_err(|e| e.to_string())?[0];
            self.dev
                .begin_command_buffer(
                    cb,
                    &vk::CommandBufferBeginInfo::default()
                        .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
                )
                .map_err(|e| e.to_string())?;
            self.dev
                .cmd_bind_pipeline(cb, vk::PipelineBindPoint::COMPUTE, p.pipe);
            self.dev.cmd_bind_descriptor_sets(
                cb,
                vk::PipelineBindPoint::COMPUTE,
                p.layout,
                0,
                &[p.set],
                &[],
            );
            self.dev
                .cmd_push_constants(cb, p.layout, vk::ShaderStageFlags::COMPUTE, 0, push);
            for _ in 0..repeat {
                // One dimension only: callers keep `groups` within the
                // device's maxComputeWorkGroupCount[0].
                self.dev.cmd_dispatch(cb, groups, 1, 1);
            }
            self.dev.end_command_buffer(cb).map_err(|e| e.to_string())?;
            let fence = self
                .dev
                .create_fence(&vk::FenceCreateInfo::default(), None)
                .map_err(|e| e.to_string())?;
            let cbs = [cb];
            let submit = [vk::SubmitInfo::default().command_buffers(&cbs)];
            let start = Instant::now();
            self.dev
                .queue_submit(self.queue, &submit, fence)
                .map_err(|e| e.to_string())?;
            let waited = self.dev.wait_for_fences(&[fence], true, 60_000_000_000);
            let t = start.elapsed();
            self.dev.destroy_fence(fence, None);
            self.dev.free_command_buffers(self.pool, &cbs);
            waited.map_err(|e| format!("GPU did not finish ({e})"))?;
            Ok(t)
        }
    }

    /// GFLOPS of an FMA shader: calibrate the loop count on a short run,
    /// then time one dispatch sized to about `dur`.
    fn flops(&self, spv: &[u8], fp64: bool, dur: Duration) -> Result<f64, String> {
        let groups = 2048u32; // 524,288 invocations: enough to fill any GPU
        let elem = if fp64 { 8 } else { 4 };
        let (out, mem) = self.buffer(groups as u64 * GROUP as u64 * elem)?;
        let p = self.pipeline(spv, 1)?;
        self.bind(&p, &[out]);
        let push = |iters: u32| {
            [
                iters.to_le_bytes(),
                0.999_f32.to_le_bytes(),
                0.001_f32.to_le_bytes(),
            ]
            .concat()
        };
        let mut iters = 64u32;
        // Grow until a dispatch takes a measurable time (≥ 20 ms).
        let mut t = self.dispatch(&p, groups, 1, &push(iters))?;
        while t < Duration::from_millis(20) && iters < (1 << 24) {
            iters *= 4;
            t = self.dispatch(&p, groups, 1, &push(iters))?;
        }
        let scale = (dur.as_secs_f64() / t.as_secs_f64()).clamp(1.0, 256.0);
        let iters = ((iters as f64 * scale) as u64).min(u32::MAX as u64) as u32;
        let t = self.dispatch(&p, groups, 1, &push(iters))?;
        p.destroy(&self.dev);
        self.free(out, mem);
        let flops = groups as f64 * GROUP as f64 * iters as f64 * 8.0 * 4.0 * 2.0;
        Ok(flops / t.as_secs_f64() / 1e9)
    }

    /// GB/s copying between two buffers (read + written bytes).
    fn copy_bandwidth(&self, v: &Vk, pd: vk::PhysicalDevice, dur: Duration) -> Result<f64, String> {
        // Up to 256 MiB per buffer, at most 1/8 of the largest device heap.
        let heap = self.mem_props.memory_heaps[..self.mem_props.memory_heap_count as usize]
            .iter()
            .filter(|h| h.flags.contains(vk::MemoryHeapFlags::DEVICE_LOCAL))
            .map(|h| h.size)
            .max()
            .unwrap_or(1 << 30);
        // SAFETY: pd is valid.
        let max_x = unsafe { v.instance.get_physical_device_properties(pd) }
            .limits
            .max_compute_work_group_count[0];
        let bytes = (256u64 << 20)
            .min(heap / 8)
            .min(max_x as u64 * GROUP as u64 * 16);
        let groups = (bytes / 16 / GROUP as u64) as u32;
        let bytes = groups as u64 * GROUP as u64 * 16;
        let (src, m1) = self.buffer(bytes)?;
        let (dst, m2) = self.buffer(bytes)?;
        let p = self.pipeline(COPY_SPV, 2)?;
        self.bind(&p, &[src, dst]);
        let push = [0u8; 12];
        let t1 = self.dispatch(&p, groups, 1, &push)?; // warm-up and calibration
        let repeat = ((dur.as_secs_f64() / t1.as_secs_f64().max(1e-4)) as u32).clamp(1, 2000);
        let t = self.dispatch(&p, groups, repeat, &push)?;
        p.destroy(&self.dev);
        self.free(src, m1);
        self.free(dst, m2);
        Ok(2.0 * bytes as f64 * repeat as f64 / t.as_secs_f64() / 1e9)
    }

    fn free(&self, b: vk::Buffer, m: vk::DeviceMemory) {
        // SAFETY: the GPU is idle (every dispatch waits on its fence).
        unsafe {
            self.dev.destroy_buffer(b, None);
            self.dev.free_memory(m, None);
        }
    }
}

/// Continuous GPU load for the stability test: the FP32 shader, with its
/// output read back after each round and compared with the first round.
/// Same inputs must give bit-identical outputs; a difference means the GPU
/// computed something wrong (unstable clocks, overheating, failing memory).
pub struct Load {
    // Field order = drop order: GPU objects before the instance.
    dev: Device,
    pipe: Option<Pipe>,
    out: (vk::Buffer, vk::DeviceMemory),
    ptr: *const u32,
    words: usize,
    groups: u32,
    iters: u32,
    reference: Option<u64>,
    _vk: Vk,
}

// The handles are used from one thread at a time (moved into the worker).
unsafe impl Send for Load {}

impl Load {
    /// Prepare GPU `index`; one round is sized to about `round`.
    pub fn new(index: usize, round: Duration) -> Result<Load, String> {
        let v = Vk::new()?;
        // SAFETY: as in list().
        let pd = *unsafe { v.instance.enumerate_physical_devices() }
            .map_err(|e| e.to_string())?
            .get(index)
            .ok_or("GPU not found")?;
        let dev = Device::new(&v, pd, false)?;
        let groups = 2048u32;
        let words = (groups * GROUP) as usize;
        let flags = vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;
        let out = dev.buffer_with(words as u64 * 4, flags)?;
        // SAFETY: host-visible memory, mapped once for the life of the load.
        let ptr = unsafe {
            dev.dev
                .map_memory(out.1, 0, vk::WHOLE_SIZE, vk::MemoryMapFlags::empty())
        }
        .map_err(|e| e.to_string())? as *const u32;
        let pipe = dev.pipeline(FP32_SPV, 1)?;
        dev.bind(&pipe, &[out.0]);
        let mut load = Load {
            dev,
            pipe: Some(pipe),
            out,
            ptr,
            words,
            groups,
            iters: 256,
            reference: None,
            _vk: v,
        };
        // Size the loop so a round takes about `round`.
        let mut t = load.dispatch()?;
        while t < round / 4 && load.iters < (1 << 22) {
            load.iters *= 2;
            t = load.dispatch()?;
        }
        Ok(load)
    }

    fn dispatch(&self) -> Result<Duration, String> {
        let push = [
            self.iters.to_le_bytes(),
            0.999_f32.to_le_bytes(),
            0.001_f32.to_le_bytes(),
        ]
        .concat();
        self.dev.dispatch(
            self.pipe.as_ref().expect("pipeline lives until drop"),
            self.groups,
            1,
            &push,
        )
    }

    /// One round: dispatch, then check the output. Err describes a fault.
    pub fn round(&mut self) -> Result<(), String> {
        self.dispatch()?;
        // SAFETY: the dispatch has finished (fence waited); coherent memory.
        let data = unsafe { std::slice::from_raw_parts(self.ptr, self.words) };
        let sum = data.iter().fold(0u64, |a, &w| a.rotate_left(1) ^ w as u64);
        match self.reference {
            None => self.reference = Some(sum),
            Some(r) if r != sum => {
                let bad = data.iter().filter(|w| !w.is_finite_bits()).count();
                return Err(format!("the graphics card returned different results for the same work (checksum {sum:016x}, expected {r:016x}; {bad} invalid values)"));
            }
            _ => {}
        }
        Ok(())
    }
}

/// f32 bit patterns that are NaN or infinite (for the error message).
trait FiniteBits {
    fn is_finite_bits(&self) -> bool;
}
impl FiniteBits for u32 {
    fn is_finite_bits(&self) -> bool {
        f32::from_bits(*self).is_finite()
    }
}

impl Drop for Load {
    fn drop(&mut self) {
        // SAFETY: idle device (every dispatch waits); unmap before freeing.
        unsafe {
            let _ = self.dev.dev.device_wait_idle();
            self.dev.dev.unmap_memory(self.out.1);
        }
        if let Some(p) = self.pipe.take() {
            p.destroy(&self.dev.dev);
        }
        self.dev.free(self.out.0, self.out.1);
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        // SAFETY: all work finished; children destroyed before the device.
        unsafe {
            let _ = self.dev.device_wait_idle();
            self.dev.destroy_command_pool(self.pool, None);
            self.dev.destroy_device(None);
        }
    }
}

struct Pipe {
    pipe: vk::Pipeline,
    layout: vk::PipelineLayout,
    dsl: vk::DescriptorSetLayout,
    dpool: vk::DescriptorPool,
    set: vk::DescriptorSet,
}

impl Pipe {
    fn destroy(self, dev: &ash::Device) {
        let _ = self.set; // freed with its pool
                          // SAFETY: the GPU is idle; objects were created on `dev`.
        unsafe {
            dev.destroy_pipeline(self.pipe, None);
            dev.destroy_pipeline_layout(self.layout, None);
            dev.destroy_descriptor_set_layout(self.dsl, None);
            dev.destroy_descriptor_pool(self.dpool, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_are_short_and_plain() {
        assert_eq!(slug("NVIDIA GeForce RTX 4070"), "nvidia-geforce-rtx-4070");
        assert_eq!(
            slug("llvmpipe (LLVM 19.1.7, 256 bits)"),
            "llvmpipe-llvm-19-1-7-256-bits"
        );
        assert!(slug("AMD Radeon RX 7900 XTX (RADV NAVI31) with a very long name").len() <= 32);
    }

    #[test]
    fn load_rounds_agree() {
        let Some(g) = list().into_iter().next() else {
            return;
        };
        let mut l = Load::new(g.index, Duration::from_millis(40)).unwrap();
        for _ in 0..3 {
            l.round().unwrap();
        }
    }

    /// Runs where a Vulkan driver exists (Mesa's software renderer is enough).
    #[test]
    fn measures_on_any_vulkan_device() {
        let gpus = list();
        let Some(g) = gpus.first() else {
            eprintln!("no Vulkan device here; skipping");
            return;
        };
        let ms = Duration::from_millis(100);
        assert!(run(g.index, Test::Fp32, ms).unwrap() > 0.0);
        assert!(run(g.index, Test::Mem, ms).unwrap() > 0.0);
        if g.fp64 {
            assert!(run(g.index, Test::Fp64, ms).unwrap() > 0.0);
        }
    }
}
