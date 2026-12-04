# Exports RF-DETR-Seg Nano (Roboflow, Apache-2.0, COCO weights) as rfdetr-seg-nano.onnx in the current folder
# (132 MB, input "input" 1x3x312x312; outputs "dets" 1x100x4, "labels" 1x100x91, "masks" 1x100x78x78):
#   uv run --python 3.12 --with "rfdetr[onnx]" python export.py
from rfdetr import RFDETRSegNano

RFDETRSegNano().export(format="onnx", output_dir=".")
