realesrgan-ncnn-vulkan, shipped beside Open-Pod Nitro
=====================================================

Open-Pod Nitro runs this separate program to enlarge the texture pages of the player's own
copy of POD into HD textures, on the player's machine ([textures.generate] in nitro.toml). The
program and its model come unmodified from the official portable build of Real-ESRGAN
(https://github.com/xinntao/Real-ESRGAN, release v0.2.5.0,
realesrgan-ncnn-vulkan-20220424-<platform>.zip).

- realesrgan-ncnn-vulkan: MIT, Copyright (c) 2021 Xintao Wang, with realsr-ncnn-vulkan,
  MIT, Copyright (c) 2019 nihui: realesrgan-ncnn-vulkan.txt.
- ncnn (Tencent), built into it: BSD 3-Clause, with zlib and BSD 2-Clause parts: ncnn.txt.
- Real-ESRGAN (Xintao Wang), whose network and trained model realesrgan-x4plus the program
  runs: BSD 3-Clause, Real-ESRGAN.txt. The model files carry no licence of their own; their
  terms are assumed to be Real-ESRGAN's, still to be confirmed with the author.
- vcomp140.dll (Windows only): Microsoft's OpenMP runtime, from the Visual C++ redistributable
  files (VC\Redist\MSVC\<version>\x64\Microsoft.VC143.OpenMP), under the Visual Studio licence
  terms for distributable code. Its debug build, vcomp140d.dll, is not redistributable and is
  never shipped.

Neither the authors of these programs nor Ubisoft endorse Open-Pod Nitro. The HD pictures the
program makes come from the player's copy of the game: never share them.
