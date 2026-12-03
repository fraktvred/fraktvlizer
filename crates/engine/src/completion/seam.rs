//! What `completion` asks of the GPU, and wgpu's answer: map a buffer when an encoder is submitted, read
//! it if it is mapped, unmap it, and report when submitted work is done. The tests' answer is `fake.rs`.
use super::Report;

/// A buffer the GPU copies into and the CPU reads.
pub trait Mappable {
    /// What a map rides on until it is submitted.
    type Encoder;
    /// Map for reading once `encoder` is submitted; the callback answers `report` (or drops it unfired).
    fn map_on_submit(&self, encoder: &Self::Encoder, report: Report);
    /// Hand the bytes to `read` if the buffer is mapped; whether it was. Asked whatever the callback said.
    fn read_mapped(&self, read: &mut dyn FnMut(&[u8])) -> bool;
    /// Give the buffer back to the GPU; only while mapped or with a map pending (else wgpu reports an error).
    fn unmap(&self);
}

/// Where submitted work is reported done.
pub trait Queue {
    /// `report` is answered once all work submitted so far is done (or dropped unfired).
    fn on_done(&self, report: Report);
}

impl Mappable for wgpu::Buffer {
    type Encoder = wgpu::CommandEncoder;

    fn map_on_submit(&self, encoder: &wgpu::CommandEncoder, report: Report) {
        encoder.map_buffer_on_submit(self, wgpu::MapMode::Read, .., move |result| report.answer(result.is_ok()));
    }

    fn read_mapped(&self, read: &mut dyn FnMut(&[u8])) -> bool {
        let Ok(bytes) = self.get_mapped_range(..) else { return false };
        read(&bytes);
        true
    }

    fn unmap(&self) {
        wgpu::Buffer::unmap(self);
    }
}

impl Queue for wgpu::Queue {
    fn on_done(&self, report: Report) {
        self.on_submitted_work_done(move || report.answer(true));
    }
}
