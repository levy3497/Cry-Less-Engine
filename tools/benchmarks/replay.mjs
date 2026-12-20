// For a successful data.state, before adding ops or the session envelope.
// Keep the original response available until the next request succeeds.
export function packState(state) {
  if (!state.meshes) return state;
  const meshes = state.meshes.map(({ id, triangles }) => {
    const bytes = Buffer.alloc(triangles.length * 36);
    let offset = 0;
    for (const face of triangles) {
      for (const vertex of face) {
        for (const value of vertex) offset = bytes.writeFloatLE(value, offset);
      }
    }
    return { id, triangles: "f32le:" + bytes.toString("base64") };
  });
  return { ...state, meshes };
}
