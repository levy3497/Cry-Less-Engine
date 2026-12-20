from street_capture import capture_scene
with capture_scene() as (j, pair):
    j['state']['camera'].update(position=[1, 2.4, 6], target=[0, 1, 3])
    walker = j['state']['objects'][1]
    for backend in ['dx12', 'vulkan']:
        walker.pop('material', None)
        skin = pair(True, backend)
        unlit = pair(False, backend)
        walker['material'] = 'fur_shell'
        fur = pair(True, backend)
        plain = pair(False, backend)
        masks = []
        for a, b, c, d in zip(skin, unlit, fur, plain):
            masks.append({i // 3 for i, (x, y, z, w) in enumerate(zip(a, b, c, d)) if y == w and abs(x - z) > 10 and (z < x)})
        print(backend, len(masks[0]), len(masks[1]), len(masks[0] ^ masks[1]), flush=True)
        assert min(map(len, masks)) > 10 and len(masks[0] ^ masks[1]) > 10
