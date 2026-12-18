"""Offline supplemental license texts for exact reviewed registry archives.

The URLs identify the upstream files. This module never fetches them. See
docs/notice-gaps.md for the archive revisions and remaining review work.
"""

from dataclasses import dataclass
from hashlib import sha256
import os
from pathlib import Path
import stat


ROOT = Path(__file__).resolve().parents[1]


@dataclass(frozen=True)
class Source:
    filename: str
    url: str
    sha256: str

    @property
    def label(self):
        return f"Upstream license: {self.url} SHA-256 {self.sha256}"


_WASMI = Source(
    "wasmi-2.0.6-MIT.txt",
    "https://raw.githubusercontent.com/wasmi-labs/wasmi/73043945031ca07ab283bcad9d0d45c0c01cb4c7/LICENSE-MIT",
    "172bc1497507c1c363496bc23b0f16de8fa8e94befa85db6c8d9fa790e0a8657",
)

# Keyed by name, exact version and Cargo.lock archive SHA-256. Do not carry
# terms forward to an unreviewed release, even within the same upstream repo.
PINNED = {
    ("profiling", "1.0.18", "3d595e54a326bc53c1c197b32d295e14b169e3cfeaa8dc82b529f947fba6bcf5"): Source(
        "profiling-1.0.18-MIT.txt",
        "https://raw.githubusercontent.com/aclysma/profiling/8271551172eb6fa4cba47369aedd93790c623df9/LICENSE-MIT",
        "c8167fdeeed46d3f244d3f85c5bf998ce889343691c32be2c61a8bc4b5c08333",
    ),
    ("spirv", "0.4.0+sdk-1.4.341.0", "d9571ea910ebd84c86af4b3ed27f9dbdc6ad06f17c5f96146b2b671e2976744f"): Source(
        "spirv-0.4.0+sdk-1.4.341.0-Apache-2.0.txt",
        "https://raw.githubusercontent.com/gfx-rs/rspirv/8afc3d0ac8e158128cd1410bb2e4b4c26ab11bb4/LICENSE",
        "cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30",
    ),
    ("wasmi", "2.0.6", "f3f534336d3e3b8dbb46536709482591cfecfc1efa060424242c2a7b0ad1a5ce"): _WASMI,
    ("wasmi_collections", "2.0.6", "8b07dc3cdaeec8e0502b5fb00e92dbf1db10ee8c5324972b7045e68f896289f3"): _WASMI,
    ("wasmi_core", "2.0.6", "330754f7444461731da70bfb6f675be079745f1489effa33050907dda71a0a4e"): _WASMI,
    ("wasmi_ir", "2.0.6", "1087dd09108e51ea829e584f80443c1c424b811898eda4a832c660294051a3b0"): _WASMI,
    ("wasmparser", "0.228.0", "4abf1132c1fdf747d56bbc1bb52152400c70f336870f968b85e89ea422198ae3"): Source(
        "wasmparser-0.228.0-Apache-2.0.txt",
        "https://raw.githubusercontent.com/bytecodealliance/wasm-tools/e66235859a6ec0502bf6f9dcc358953eda4cafcc/LICENSE-APACHE",
        "a60eea817514531668d7e00765731449fe14d059d3249e0bc93b36de45f759f2",
    ),
}


def pinned_documents(name, version, checksum):
    """Return unchanged verified UTF-8 text. Never substitute a generic template."""
    source = PINNED.get((name, version, checksum))
    if source is None:
        return {}
    path = ROOT
    for part in ("LICENSES", "third-party", source.filename):
        path /= part
        info = path.lstat()
        if stat.S_ISLNK(info.st_mode) or (
            getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT
        ):
            raise ValueError("Redirected upstream license path")
    if not stat.S_ISREG(info.st_mode) or info.st_nlink != 1 or not 0 < info.st_size <= 24 * 1024:
        raise ValueError("Invalid upstream license file")
    with path.open("rb") as stream:
        if not os.path.samestat(info, os.fstat(stream.fileno())):
            raise ValueError("Upstream license changed while opening")
        data = stream.read(info.st_size + 1)
    if len(data) != info.st_size or sha256(data).hexdigest() != source.sha256:
        raise ValueError(f"Upstream license checksum mismatch for {name} {version}")
    return {source.label: data.decode("utf-8")}
