# Exports RF-DETR-Seg Nano (Roboflow, Apache-2.0, COCO weights) as rfdetr-seg-nano.onnx in the current folder
# (132 MB, input "input" 1x3x312x312; outputs "dets" 1x100x4, "labels" 1x100x91, "masks" 1x100x78x78), with a
# COREML_CACHE_KEY in its metadata: ONNX Runtime's CoreML cache needs it, else every load compiles the model again.
#   uv run --python 3.12 --with "rfdetr[onnx]" python export.py
# The probe's own model only: the app downloads a published export (MODEL_URL in crates/engine/src/people.rs) and
# writes the cache key into it itself.
import onnx
from rfdetr import RFDETRSegNano

RFDETRSegNano().export(format="onnx", output_dir=".")
model = onnx.load("rfdetr-seg-nano.onnx")
key = model.metadata_props.add()
key.key, key.value = "COREML_CACHE_KEY", "rfdetrsegnanococo1"
onnx.save(model, "rfdetr-seg-nano.onnx")
