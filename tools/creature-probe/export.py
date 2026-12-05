"""Exports the probe's one picture as one ONNX graph for the app: outline picture in, creature picture out.

The fixed noise (seed 7), the one timestep and the Euler step are baked in, taken from a real run of the
pipeline (not worked out again), and the four prompts' text embeddings are saved beside it as plain floats, so
the app needs no text encoder, tokenizer or scheduler. The graph is checked against diffusers on the same outline
before anything is timed: a fast, wrong export is the likely failure.

    HF_HOME=$PWD/models HF_HUB_OFFLINE=1 uv run --python 3.12 --with torch --with diffusers --with transformers \
      --with accelerate --with pillow --with onnx --with onnxruntime --with onnxconverter-common \
      python export.py out/onnx [size]

Writes `creatures.onnx` (fp16 weights, fp32 inputs and output) and `<creature>.embeds` (77 × 768 little-endian
f32) per creature. `size` (default 512) is the picture's side; the UNet works on a latent an eighth of it.
"""

import os
import sys

import numpy as np
import torch

from probe import CREATURES, SEED, crowd, INPUTS, load

SIZE = int(sys.argv[2]) if len(sys.argv) > 2 else 512


class OneStep(torch.nn.Module):
    """control (1, 3, S, S, 0..1) and embeds (1, 77, 768) to the picture (1, 3, S, S, 0..1): ControlNet and UNet once
    from the baked noise, the Euler step to the clean latent, TAESD's decoder."""

    def __init__(self, pipe, latents, t, sigma):
        super().__init__()
        self.unet, self.controlnet, self.decoder = pipe.unet, pipe.controlnet, pipe.vae.decoder
        self.register_buffer("latents", latents)
        self.register_buffer("t", t)
        self.sigma = float(sigma)
        self.vae_scale = float(pipe.vae.config.scaling_factor)

    def forward(self, control, embeds):
        # EulerDiscreteScheduler.scale_model_input, then step to sigma 0: x0 = x - sigma * eps
        model_input = self.latents / ((self.sigma**2 + 1) ** 0.5)
        down, mid = self.controlnet(model_input, self.t, encoder_hidden_states=embeds, controlnet_cond=control,
                                    return_dict=False)
        eps = self.unet(model_input, self.t, encoder_hidden_states=embeds, down_block_additional_residuals=down,
                        mid_block_additional_residual=mid, return_dict=False)[0]
        clean = self.latents - self.sigma * eps
        # TAESD's decoder gives -1..1 (diffusers' convention), the pipeline's postprocessing maps it to 0..1
        return (self.decoder(clean / self.vae_scale) / 2 + 0.5).clamp(0, 1)


def main():
    out = sys.argv[1]
    os.makedirs(out, exist_ok=True)
    pipe = load_fp32()
    prompt = CREATURES["penguins"]
    embeds, _ = pipe.encode_prompt(prompt, "cpu", 1, False)
    for name, text in CREATURES.items():
        e, _ = pipe.encode_prompt(text, "cpu", 1, False)
        e.float().numpy().astype("<f4").tofile(f"{out}/{name}.embeds")

    mask, depth = crowd(1.0)
    control = INPUTS["outline"](mask, depth).convert("RGB").resize((SIZE, SIZE))

    # one real run, its UNet input and timestep caught on the way, and its picture to check the export against
    caught = {}
    forward = pipe.unet.forward

    def catch(sample, timestep, *args, **kwargs):
        caught.setdefault("sample", sample.detach().clone())
        caught.setdefault("t", torch.as_tensor(timestep).detach().clone())
        return forward(sample, timestep, *args, **kwargs)

    pipe.unet.forward = catch
    generator = torch.Generator(device="cpu").manual_seed(SEED)
    reference = pipe(prompt_embeds=embeds, image=control, width=SIZE, height=SIZE, num_inference_steps=1,
                     guidance_scale=0.0, generator=generator, output_type="np").images[0]
    pipe.unet.forward = forward
    sigma = pipe.scheduler.sigmas[0]
    # the UNet saw the noise already scaled: undo it, so the module's own scaling is the scheduler's
    latents = caught["sample"] * ((sigma**2 + 1) ** 0.5)
    print(f"timestep {caught['t'].item():.1f}, sigma {float(sigma):.3f}")

    module = OneStep(pipe, latents, caught["t"].reshape(1).float(), sigma).eval()
    control_t = torch.from_numpy(np.asarray(control, dtype=np.float32) / 255).permute(2, 0, 1)[None]
    with torch.no_grad():
        mine = module(control_t, embeds).permute(0, 2, 3, 1)[0].numpy()
    print(f"module vs diffusers: mean difference {np.abs(mine - reference).mean():.4f} (0..1)")

    fp32 = f"{out}/creatures-fp32.onnx"
    torch.onnx.export(module, (control_t, embeds), fp32, input_names=["control", "embeds"], output_names=["picture"],
                      opset_version=17, dynamo=False)
    import onnx
    import onnxruntime
    from onnxconverter_common import float16

    # Cast nodes stay as they are: converted, the timestep's cast to float came out typed fp16 and would not load
    model = float16.convert_float_to_float16(onnx.load(fp32), keep_io_types=True,
                                             op_block_list=float16.DEFAULT_OP_BLOCK_LIST + ["Cast"])
    onnx.save(model, f"{out}/creatures.onnx")
    for path in [fp32, f"{out}/creatures.onnx"]:
        session = onnxruntime.InferenceSession(path, providers=["CPUExecutionProvider"])
        got = session.run(None, {"control": control_t.numpy(), "embeds": embeds.float().numpy()})[0]
        got = got.transpose(0, 2, 3, 1)[0]
        print(f"{os.path.basename(path)} vs diffusers: mean difference {np.abs(got - reference).mean():.4f}, "
              f"{os.path.getsize(path) / 1e9:.2f} GB")
    from PIL import Image

    Image.fromarray((np.concatenate([reference, got], axis=1) * 255).astype(np.uint8)).save(f"{out}/check.png")


def load_fp32():
    """The probe's pipeline in fp32 on the CPU: the export traces it there."""
    pipe = load("cpu")
    return pipe.to(torch.float32)


if __name__ == "__main__":
    with torch.no_grad():
        main()
