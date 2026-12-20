from street_capture import capture_scene
with capture_scene() as (j, pair):
    for dist in [3, 7, 12]:
        j['state']['camera'].update(position=[0, 1.6, 3 + dist], target=[0, 0.9, 3])
        j['state']['sun']['direction'] = [0.3, -1, -0.6 if dist == 3 else 0.6]
        walker = j['state']['objects'][1]
        walker.pop('material', None)
        base = pair(False, 'dx12')
        for material in ['fur_cards', 'fur_shell']:
            walker['material'] = material
            coated = pair(False, 'dx12')
            masks = [set((i // 3 for i, (a, b) in enumerate(zip(x, y)) if a != b)) for x, y in zip(base, coated)]
            print(dist, material, len(masks[0]), len(masks[1]), len(masks[0] ^ masks[1]), flush=True)
            assert (len(masks[0] ^ masks[1]) > 0) == (dist < 10)
