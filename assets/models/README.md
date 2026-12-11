# Models

Used by `crates/automask` for automatic masks. Both run on this computer;
no photo ever leaves it.

| File | Selects | Source | Licence | SHA-256 |
|---|---|---|---|---|
| `u2netp.onnx` (bundled, 4.6 MB) | the subject | U²-Net-p by Xuebin Qin et al. ([paper](https://arxiv.org/abs/2005.09007), [code](https://github.com/xuebinqin/U-2-Net)); ONNX export from [BritishWerewolf/U-2-Netp](https://huggingface.co/BritishWerewolf/U-2-Netp) at `7112208` | Apache-2.0 | `309c8469258dda742793dce0ebea8e6dd393174f89934733ecc8b14c76f4ddd8` |
| `skyseg.onnx` (downloaded on first use, 176 MB) | the sky | [Sky-Segmentation-and-Post-processing](https://github.com/xiongzhu666/Sky-Segmentation-and-Post-processing) by xiongzhu666; ONNX file from [JianyuanWang/skyseg](https://huggingface.co/JianyuanWang/skyseg) at `3ba8c6d` | MIT | `ab9c34c64c3d821220a2886a4a06da4642ffa14d5b30e8d5339056a089aa1d39` |

The sky model is too big to ship with the app, so the first Sky mask
downloads it (once, after asking) into the app's data folder; the file is
checked against the hash above before it is used.
