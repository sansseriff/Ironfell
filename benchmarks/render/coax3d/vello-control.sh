#!/bin/zsh
# Run from the repository root with the normal macOS Iron toolchain.
# Export only source files. The editor and the workspace checkout stay untouched.
set -eu
root=$PWD
tmp=$(mktemp -d /tmp/iron-vello.XXXXXX)
echo "Temporary source export: $tmp"
git archive 5d6481d4 src src-native benchmarks/render Cargo.toml Cargo.lock build.rs rust-toolchain.toml .cargo .claude/skills/run-iron/build.sh | tar -x -C "$tmp"
if [[ ${GATE:-0} = 0 ]]; then
mv "$tmp/src/vector" "$tmp/orig"
git archive 75a8063a src/vector | tar -x -C "$tmp"
fi
cd "$tmp"
for d in assets public target node_modules; do ln -s "$root/$d" .; done
cp -cR "$root/src-ui" .
cp "$root"/{index.html,package.json,svelte.config.js,vite.config.ts,tsconfig*.json} .
if [[ ${GATE:-0} = 1 ]]; then
  # Retain every ordinary invalidation, remove only the unconditional live wake.
  sed -i '' 's/let changed = live$/let changed = false/' src/lib.rs
  PROFILE=wasm-bench BACKENDS=webgpu .claude/skills/run-iron/build.sh
  exec bun run dev --port 5381 --strictPort --force
fi
sed -i '' '/^lyon_tessellation =/a\
vello_gpu = { version="0.3.0", default-features=false, features=["wgpu"] }\
vello_common = { version="0.3.0", default-features=false }
' Cargo.toml
sed -i '' 's/^        VectorPlugin,$/        VectorPlugin::default(),/' src/bevy_app/mod.rs
python3 - <<'PY'
p='src/vector/hybrid.rs'
s=open(p).read()
i=s.index('                if let (Shape::Series(s), Brush::Solid(color))')
s=s[:i]+'''                if let Shape::Series(s) = shape
                    && s.dots && js_sys::Reflect::get(&js_sys::global(), &"__ironPathOnly".into()).unwrap().is_truthy()
                {
                    scratch.truncate(0);
                    for i in 0..s.x.len() {
                        if let Some(p) = s.sample(i) {
                            scratch.extend(kurbo::Circle::new(p, style.width * 0.5).path_elements(0.02));
                        }
                    }
                    scene.set_fill_rule(Fill::NonZero);
                    scene.fill_path(scratch);
                    emitted += 1;
                    continue;
                }
'''+s[i:]
open(p,'w').write(s)
PY
PROFILE=wasm-bench BACKENDS=webgpu .claude/skills/run-iron/build.sh
bun run dev --port 5380 --strictPort --force
