pub enum StringHashMapNext { Entry, End, AllocationFailed }
extern "c" fn ak_std_empty_array_list[T: Copy]() -> own ArrayList[T] effects(foreign);
extern "c" fn ak_std_release_array_list[T: Copy](resource: own ArrayList[T]) -> unit effects(foreign, release);
extern "c" fn ak_std_array_list_len['l, T: Copy](list: &'l ArrayList[T]) -> u32 effects(foreign);
extern "c" fn ak_std_array_list_capacity['l, T: Copy](list: &'l ArrayList[T]) -> u32 effects(foreign);
extern "c" fn ak_std_array_list_clear['l, T: Copy](list: &'l mut ArrayList[T]) -> unit effects(foreign);
extern "c" fn ak_std_array_list_sort['l, T: Copy](list: &'l mut ArrayList[T]) -> unit effects(foreign);
extern "c" fn ak_std_array_list_lower_bound['l, T: Copy](list: &'l ArrayList[T], value: u64) -> u32 effects(foreign);
extern "c" fn ak_std_array_list_reserve['l, 'a, T: Copy](list: &'l mut ArrayList[T], allocator: &'a Allocator, capacity: u32) -> u32 effects(allocate, foreign);
extern "c" fn ak_std_array_list_append['l, 'a, T: Copy](list: &'l mut ArrayList[T], allocator: &'a Allocator, value: u64) -> u32 effects(allocate, foreign);
extern "c" fn ak_std_array_list_insert['l, 'a, T: Copy](list: &'l mut ArrayList[T], allocator: &'a Allocator, index: u32, value: u64) -> u32 effects(allocate, foreign);
extern "c" fn ak_std_array_list_get['l, 'out, T: Copy](list: &'l ArrayList[T], index: u32, output: &'out mut u64) -> u32 effects(foreign);
extern "c" fn ak_std_array_list_pop['l, 'out, T: Copy](list: &'l mut ArrayList[T], output: &'out mut u64) -> u32 effects(foreign);
extern "c" fn ak_std_array_list_ordered_remove['l, 'out, T: Copy](list: &'l mut ArrayList[T], index: u32, output: &'out mut u64) -> u32 effects(foreign);

pub fn empty_array_list[T: Copy]() -> own ArrayList[T] effects(foreign) {
    return ak_std_empty_array_list[T]();
}

pub fn release_array_list[T: Copy](resource: own ArrayList[T]) -> unit effects(foreign, release) {
    ak_std_release_array_list[T](move(resource));
    return unit;
}

pub fn array_list_len['l, T: Copy](list: &'l ArrayList[T]) -> u32 effects(foreign) {
    return ak_std_array_list_len['l, T](copy(list));
}

pub fn array_list_capacity['l, T: Copy](list: &'l ArrayList[T]) -> u32 effects(foreign) {
    return ak_std_array_list_capacity['l, T](copy(list));
}

pub fn array_list_clear['l, T: Copy](list: &'l mut ArrayList[T]) -> unit effects(foreign) {
    ak_std_array_list_clear['l, T](move(list));
    return unit;
}

pub fn array_list_sort['l, T: Copy](list: &'l mut ArrayList[T]) -> unit effects(foreign) {
    ak_std_array_list_sort['l, T](move(list));
    return unit;
}

pub fn array_list_lower_bound['l, T: Copy](list: &'l ArrayList[T], value: T) -> u32 effects(foreign) {
    return ak_std_array_list_lower_bound['l, T](copy(list), primitive_pack_scalar[T](copy(value)));
}

pub fn array_list_reserve['l, 'a, T: Copy](list: &'l mut ArrayList[T], allocator: &'a Allocator, capacity: u32) -> bool effects(allocate, foreign) {
    return primitive_eq_u32(ak_std_array_list_reserve['l, 'a, T](move(list), copy(allocator), copy(capacity)), 0u32);
}

pub fn array_list_append['l, 'a, T: Copy](list: &'l mut ArrayList[T], allocator: &'a Allocator, value: T) -> bool effects(allocate, foreign) {
    return primitive_eq_u32(ak_std_array_list_append['l, 'a, T](move(list), copy(allocator), primitive_pack_scalar[T](copy(value))), 0u32);
}

pub fn array_list_insert['l, 'a, T: Copy](list: &'l mut ArrayList[T], allocator: &'a Allocator, index: u32, value: T) -> bool effects(allocate, foreign) {
    return primitive_eq_u32(ak_std_array_list_insert['l, 'a, T](move(list), copy(allocator), copy(index), primitive_pack_scalar[T](copy(value))), 0u32);
}

pub fn array_list_get['l, 'o, T: Copy](list: &'l ArrayList[T], index: u32, output: &'o mut T) -> bool effects(foreign) {
    var raw_output: u64 = 0u64;
    var status: u32 = 0u32;
    region 'out {
        status = ak_std_array_list_get['l, 'out, T](copy(list), copy(index), borrow_mut['out](raw_output));
    }
    if primitive_eq_u32(copy(status), 0u32) {
        *output = primitive_unpack_scalar[T](copy(raw_output));
        return true;
    } else {
        return false;
    }
}

pub fn array_list_pop['l, 'o, T: Copy](list: &'l mut ArrayList[T], output: &'o mut T) -> bool effects(foreign) {
    var raw_output: u64 = 0u64;
    var status: u32 = 0u32;
    region 'out {
        status = ak_std_array_list_pop['l, 'out, T](move(list), borrow_mut['out](raw_output));
    }
    if primitive_eq_u32(copy(status), 0u32) {
        *output = primitive_unpack_scalar[T](copy(raw_output));
        return true;
    } else {
        return false;
    }
}

pub fn array_list_ordered_remove['l, 'o, T: Copy](list: &'l mut ArrayList[T], index: u32, output: &'o mut T) -> bool effects(foreign) {
    var raw_output: u64 = 0u64;
    var status: u32 = 0u32;
    region 'out {
        status = ak_std_array_list_ordered_remove['l, 'out, T](move(list), copy(index), borrow_mut['out](raw_output));
    }
    if primitive_eq_u32(copy(status), 0u32) {
        *output = primitive_unpack_scalar[T](copy(raw_output));
        return true;
    } else {
        return false;
    }
}

extern "c" fn ak_std_empty_hash_map[K: Copy, V: Copy]() -> own HashMap[K, V] effects(foreign);
extern "c" fn ak_std_release_hash_map[K: Copy, V: Copy](resource: own HashMap[K, V]) -> unit effects(foreign, release);
extern "c" fn ak_std_hash_map_len['m, K: Copy, V: Copy](map: &'m HashMap[K, V]) -> u32 effects(foreign);
extern "c" fn ak_std_hash_map_reserve['m, 'a, K: Copy, V: Copy](map: &'m mut HashMap[K, V], allocator: &'a Allocator, capacity: u32) -> u32 effects(allocate, foreign);
extern "c" fn ak_std_hash_map_put['m, 'a, K: Copy, V: Copy](map: &'m mut HashMap[K, V], allocator: &'a Allocator, key: u64, value: u64) -> u32 effects(allocate, foreign);
extern "c" fn ak_std_hash_map_get['m, 'out, K: Copy, V: Copy](map: &'m HashMap[K, V], key: u64, output: &'out mut u64) -> u32 effects(foreign);
extern "c" fn ak_std_hash_map_remove['m, K: Copy, V: Copy](map: &'m mut HashMap[K, V], key: u64) -> u32 effects(foreign);
extern "c" fn ak_std_hash_map_next['m, 'c, 'out, K: Copy, V: Copy](map: &'m HashMap[K, V], cursor: &'c mut u32, key: &'out mut u64, value: &'out mut u64) -> u32 effects(foreign);

pub fn empty_hash_map[K: Copy, V: Copy]() -> own HashMap[K, V] effects(foreign) {
    return ak_std_empty_hash_map[K, V]();
}

pub fn release_hash_map[K: Copy, V: Copy](resource: own HashMap[K, V]) -> unit effects(foreign, release) {
    ak_std_release_hash_map[K, V](move(resource));
    return unit;
}

pub fn hash_map_len['m, K: Copy, V: Copy](map: &'m HashMap[K, V]) -> u32 effects(foreign) {
    return ak_std_hash_map_len['m, K, V](copy(map));
}

pub fn hash_map_reserve['m, 'a, K: Copy, V: Copy](map: &'m mut HashMap[K, V], allocator: &'a Allocator, capacity: u32) -> bool effects(allocate, foreign) {
    return primitive_eq_u32(ak_std_hash_map_reserve['m, 'a, K, V](move(map), copy(allocator), copy(capacity)), 0u32);
}

pub fn hash_map_put['m, 'a, K: Copy, V: Copy](map: &'m mut HashMap[K, V], allocator: &'a Allocator, key: K, value: V) -> bool effects(allocate, foreign) {
    return primitive_eq_u32(ak_std_hash_map_put['m, 'a, K, V](move(map), copy(allocator), primitive_pack_scalar[K](copy(key)), primitive_pack_scalar[V](copy(value))), 0u32);
}

pub fn hash_map_get['m, 'o, K: Copy, V: Copy](map: &'m HashMap[K, V], key: K, output: &'o mut V) -> bool effects(foreign) {
    var raw_output: u64 = 0u64;
    var status: u32 = 0u32;
    region 'out {
        status = ak_std_hash_map_get['m, 'out, K, V](copy(map), primitive_pack_scalar[K](copy(key)), borrow_mut['out](raw_output));
    }
    if primitive_eq_u32(copy(status), 0u32) {
        *output = primitive_unpack_scalar[V](copy(raw_output));
        return true;
    } else {
        return false;
    }
}

pub fn hash_map_remove['m, K: Copy, V: Copy](map: &'m mut HashMap[K, V], key: K) -> bool effects(foreign) {
    return primitive_eq_u32(ak_std_hash_map_remove['m, K, V](move(map), primitive_pack_scalar[K](copy(key))), 0u32);
}

pub fn hash_map_next['m, 'c, 'k, 'v, K: Copy, V: Copy](map: &'m HashMap[K, V], cursor: &'c mut u32, key: &'k mut K, value: &'v mut V) -> bool effects(foreign) {
    var raw_key: u64 = 0u64;
    var raw_value: u64 = 0u64;
    var status: u32 = 0u32;
    region 'out {
        status = ak_std_hash_map_next['m, 'c, 'out, K, V](copy(map), move(cursor), borrow_mut['out](raw_key), borrow_mut['out](raw_value));
    }
    if primitive_eq_u32(copy(status), 0u32) {
        *key = primitive_unpack_scalar[K](copy(raw_key));
        *value = primitive_unpack_scalar[V](copy(raw_value));
        return true;
    } else {
        return false;
    }
}

extern "c" fn ak_std_empty_string_hash_map[V: Copy]() -> own StringHashMap[V] effects(foreign);
extern "c" fn ak_std_release_string_hash_map[V: Copy](resource: own StringHashMap[V]) -> unit effects(foreign, release);
extern "c" fn ak_std_string_hash_map_len['m, V: Copy](map: &'m StringHashMap[V]) -> u32 effects(foreign);
extern "c" fn ak_std_string_hash_map_reserve['m, 'a, V: Copy](map: &'m mut StringHashMap[V], allocator: &'a Allocator, capacity: u32) -> u32 effects(allocate, foreign);
extern "c" fn ak_std_string_hash_map_put['m, 'a, 'k, V: Copy](map: &'m mut StringHashMap[V], allocator: &'a Allocator, key: &'k ByteBuffer, value: u64) -> u32 effects(allocate, foreign);
extern "c" fn ak_std_string_hash_map_get['m, 'k, 'out, V: Copy](map: &'m StringHashMap[V], key: &'k ByteBuffer, output: &'out mut u64) -> u32 effects(foreign);
extern "c" fn ak_std_string_hash_map_remove['m, 'k, V: Copy](map: &'m mut StringHashMap[V], key: &'k ByteBuffer) -> u32 effects(foreign, release);
extern "c" fn ak_std_string_hash_map_next['m, 'c, 'k, 'a, 'out, V: Copy](map: &'m StringHashMap[V], cursor: &'c mut u32, key: &'k mut ByteBuffer, allocator: &'a Allocator, value: &'out mut u64) -> u32 effects(allocate, foreign);

pub fn empty_string_hash_map[V: Copy]() -> own StringHashMap[V] effects(foreign) {
    return ak_std_empty_string_hash_map[V]();
}

pub fn release_string_hash_map[V: Copy](resource: own StringHashMap[V]) -> unit effects(foreign, release) {
    ak_std_release_string_hash_map[V](move(resource));
    return unit;
}

pub fn string_hash_map_len['m, V: Copy](map: &'m StringHashMap[V]) -> u32 effects(foreign) {
    return ak_std_string_hash_map_len['m, V](copy(map));
}

pub fn string_hash_map_reserve['m, 'a, V: Copy](map: &'m mut StringHashMap[V], allocator: &'a Allocator, capacity: u32) -> bool effects(allocate, foreign) {
    return primitive_eq_u32(ak_std_string_hash_map_reserve['m, 'a, V](move(map), copy(allocator), copy(capacity)), 0u32);
}

pub fn string_hash_map_put['m, 'a, 'k, V: Copy](map: &'m mut StringHashMap[V], allocator: &'a Allocator, key: &'k ByteBuffer, value: V) -> bool effects(allocate, foreign) {
    return primitive_eq_u32(ak_std_string_hash_map_put['m, 'a, 'k, V](move(map), copy(allocator), copy(key), primitive_pack_scalar[V](copy(value))), 0u32);
}

pub fn string_hash_map_get['m, 'k, 'o, V: Copy](map: &'m StringHashMap[V], key: &'k ByteBuffer, output: &'o mut V) -> bool effects(foreign) {
    var raw_output: u64 = 0u64;
    var status: u32 = 0u32;
    region 'out {
        status = ak_std_string_hash_map_get['m, 'k, 'out, V](copy(map), copy(key), borrow_mut['out](raw_output));
    }
    if primitive_eq_u32(copy(status), 0u32) {
        *output = primitive_unpack_scalar[V](copy(raw_output));
        return true;
    } else {
        return false;
    }
}

pub fn string_hash_map_remove['m, 'k, V: Copy](map: &'m mut StringHashMap[V], key: &'k ByteBuffer) -> bool effects(foreign, release) {
    return primitive_eq_u32(ak_std_string_hash_map_remove['m, 'k, V](move(map), copy(key)), 0u32);
}

pub fn string_hash_map_next['m, 'c, 'k, 'a, 'v, V: Copy](map: &'m StringHashMap[V], cursor: &'c mut u32, key: &'k mut ByteBuffer, allocator: &'a Allocator, value: &'v mut V) -> StringHashMapNext effects(allocate, foreign) {
    var raw_value: u64 = 0u64;
    var status: u32 = 0u32;
    region 'out {
        status = ak_std_string_hash_map_next['m, 'c, 'k, 'a, 'out, V](copy(map), move(cursor), move(key), copy(allocator), borrow_mut['out](raw_value));
    }
    if primitive_eq_u32(copy(status), 0u32) {
        *value = primitive_unpack_scalar[V](copy(raw_value));
        return StringHashMapNext::Entry;
    } else {}
    if primitive_eq_u32(copy(status), 1u32) {
        return StringHashMapNext::End;
    } else {
        return StringHashMapNext::AllocationFailed;
    }
}
