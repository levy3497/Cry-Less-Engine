from street_capture import capture_scene
with capture_scene() as (j, pair):
    for backend in ['dx12', 'vulkan']:
        a, b = pair(True, backend)
        c, d = pair(False, backend)
        changes = sum((x != y for x, y in zip(c, d)))
        cast = sum((x != y and z == w and (x != z or y != w) for x, y, z, w in zip(a, b, c, d)))
        print(backend, changes, cast)
        assert changes > 100 and cast > 10
        j['state']['camera']['position'] = [1, 2.4, 6]
        j['state']['camera']['target'] = [0, 1, 3]
