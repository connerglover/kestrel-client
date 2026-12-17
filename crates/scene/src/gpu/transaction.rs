//! Trial world settings and color passes together. Keep the last good GPU objects.
use super::{Prepared, Renderer, Shader, g};
use crate::shader::MAX_SCRATCH;
use std::task::{Context, Poll, Waker};

fn check_budget(current: u64, proposed: u64) -> Result<(), String> {
    if current
        .checked_add(proposed)
        .is_none_or(|n| n > MAX_SCRATCH)
    {
        return Err("Current and trial shader textures together exceed 128 MiB".into());
    }
    Ok(())
}

fn finish_scope(scope: g::ErrorScopeGuard) -> Result<(), String> {
    // The pinned native wgpu-core returns a ready future. Fail closed rather
    // than blocking the calling thread if another backend defers this result.
    let ready = std::pin::pin!(scope.pop());
    match ready.poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(None) => Ok(()),
        Poll::Ready(Some(g::Error::OutOfMemory { .. })) => {
            Err("Insufficient GPU memory for shader preview".into())
        }
        Poll::Ready(Some(_)) => Err("GPU rejected the shader preview resources".into()),
        Poll::Pending => Err("Shader setup could not be verified synchronously".into()),
    }
}

struct Trial<'a> {
    renderer: &'a mut Renderer,
    previous: Option<Shader>,
    committed: bool,
}

impl Drop for Trial<'_> {
    fn drop(&mut self) {
        if !self.committed {
            self.renderer.shader = self.previous.take();
        }
    }
}

impl Renderer {
    /// Try a replacement between submissions. Retain the installed shader
    /// resources until the caller successfully renders and verifies the trial.
    /// A rejected trial restores the previous chain without recompiling it.
    ///
    /// The trusted callback may render and submit an offscreen frame. It must
    /// reject bypassed or stale frames *before* publishing, and must not change
    /// materials, replace the renderer or device, or install another shader.
    /// Only shader selection is transactional. Submitted work, texture contents
    /// and external file operations cannot be undone here.
    pub fn try_shader<T, E: From<String>>(
        &mut self,
        prepared: Prepared,
        trial: impl FnOnce(&mut Self) -> Result<T, E>,
    ) -> Result<T, E> {
        let current = self.shader.as_ref().map_or(0, |p| p.prepared.bytes());
        check_budget(current, prepared.bytes())?;
        let mut swap = Trial {
            previous: self.shader.take(),
            renderer: self,
            committed: false,
        };
        let device = &swap.renderer.device;
        let internal = device.push_error_scope(g::ErrorFilter::Internal);
        let validation = device.push_error_scope(g::ErrorFilter::Validation);
        let memory = device.push_error_scope(g::ErrorFilter::OutOfMemory);
        let setup = swap.renderer.set_shader(prepared);
        // Pop on this thread in LIFO order, before any caller-controlled work.
        finish_scope(memory)?;
        finish_scope(validation)?;
        finish_scope(internal)?;
        setup?;
        let value = trial(swap.renderer)?;
        swap.committed = true;
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peak_scratch_includes_the_retained_plan() {
        assert!(check_budget(0, MAX_SCRATCH).is_ok());
        assert!(check_budget(MAX_SCRATCH, 0).is_ok());
        assert!(check_budget(MAX_SCRATCH / 2, MAX_SCRATCH / 2).is_ok());
        assert!(check_budget(MAX_SCRATCH / 2, MAX_SCRATCH / 2 + 1).is_err());
        assert!(check_budget(1, u64::MAX).is_err());
    }
}
