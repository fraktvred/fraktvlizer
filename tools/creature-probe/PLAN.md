# Depth dream: the plan

The creature probe built into the app as a generator, **Depth dream**: an image model drawing creatures and
patterns over whoever the Kinect sees. Agreed with the user on 2026-12-05, parked on the `depth-dream` branch to be
picked up later. Findings so far are in `README.md`.

## Decided (user, 2026-12-05)

- **Name:** Depth dream (it draws patterns too, not only creatures).
- **Built-in looks:** at least 20 creatures and patterns, pre-encoded (0.2 MB each). The agent drafts about 30
  (creatures, materials such as lava or chrome, patterns such as flowers or circuitry), checks each for steadiness
  in the probe, and the user cuts the list.
- **Typed looks:** Creature is the list plus Custom; Custom shows a text box, and "a single ... standing, plain
  black background" is put round the words for steadiness. Saved with the clip.
- **Values:** Creature, Fade (default 0.25), Rate (pictures a second asked of the model, default 4), Kick, Detail
  (512 or 384 px), then Near, Far, Fill, Mirror, People. No Colour: a deliberate step away from the depth kit.
- **Model download:** a GitHub release asset of this repo, handled like the people model (Settings › Kinect:
  download, check, prepare, remove). Both precisions offered there: full (2 GB) and half (1 GB).
- **Licence:** a dialog before the download: what it is, its size, Attachment A's use restrictions in full, a link
  to the whole licence, and an "I agree" box before Download lights up. The licence texts ship with the download.
- **Windows:** ONNX Runtime with DirectML, tested on the user's NVIDIA machine. Linux: the plain silhouette.
- **Gate:** no further speed test with a show before building; watch the show's frame times when the user tries it.

## Milestones (each ends in a commit and something to try)

0. Done on this branch: `export.py`, `creatures.rs`, the licence texts, the findings.
1. **The look list.** About 30 prompts run on the recorded person and a crowd of 3 (`PEOPLE=3`); a sheet of stills
   with each one's flicker; the user keeps 20+; their embeddings exported.
2. **Depth dream on the Mac, fp32, built-in looks, model put in `models/` by hand.**
   - A session beside the people finder in `crates/people` (one ONNX Runtime environment a process), with the
     CoreML cache key.
   - An engine worker shaped like `engine/src/people.rs`: loads the model at start in the background and keeps it;
     runs only while a Depth dream clip plays, at its Rate, off the render thread.
   - The generator: the newest picture through the live silhouette (`person_in`), crossfaded over Fade; its input
     the probe's outline (checked against a recorded frame); the plain silhouette until a picture exists or
     without a model.
   - Render tests; "Heavy on the GPU" in its texts; measure memory (main's 4 GB warning).
3. **Download, prepare, remove.** Licence dialog; download through curl; the file hashed as it streams (2 GB);
   the cache key added; CoreML's compile run straight after with progress (145–191 s); Remove deletes the 4.6 GB
   compiled copy too. The user uploads the release asset; its size and SHA go into the code then. 2.01 GB fits
   under GitHub's 2 GiB asset limit, just.
4. **Custom prompts.** The CLIP text encoder as ONNX in the download (+0.5 GB; check its licence), a CLIP
   tokenizer in Rust that must reproduce the built-in embeddings, the prompt as a new clip field (JsonSchema,
   `Show::mend`, the Agent schema's size test), encoding off the render thread (about 1 s).
5. **Half precision and Detail.** fp16 that loads and matches (see README), one CoreML partition still; 384 px
   tried in the probe for quality and speed first; a graph per size, sharing one weights file if ONNX allows.
6. **Windows (DirectML).** As the people finder sets up there; untried until the user runs it; the silhouette if
   the session fails. Shipping DirectML's DLL is a release decision for the user.

## Risks

- Memory: a 2 GB model, the people model and CoreML's share against the 4 GB warning.
- Disk: about 7 GB with the full model and its compiled copy.
- Load: 50 s even from the cache, so a Depth dream clip shows the silhouette for the first minute after a start.
- The show beside the model on the GPU is unmeasured; Rate is the lever.
- Custom prompts may flicker more than the checked list.
