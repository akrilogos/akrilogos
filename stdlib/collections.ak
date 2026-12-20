pub enum StringHashMapNext { Entry, End, AllocationFailed }
extern "c" fn ak_std_empty_array_list[T: Scalar]() -> own ArrayList[T] effects(foreign);
extern "c" fn ak_std_release_array_list[T: Scalar](resource: own ArrayList[T]) -> unit effects(foreign, release);
extern "c" fn ak_std_array_list_len['l, T: Scalar](list: &'l ArrayList[T]) -> u32 effects(foreign);
extern "c" fn ak_std_array_list_capacity['l, T: Scalar](list: &'l ArrayList[T]) -> u32 effects(foreign);
extern "c" fn ak_std_array_list_clear['l, T: Scalar](list: &'l mut ArrayList[T]) -> unit effects(foreign);
extern "c" fn ak_std_array_list_sort['l, T: Scalar](list: &'l mut ArrayList[T]) -> unit effects(foreign);
extern "c" fn ak_std_array_list_lower_bound['l, T: Scalar](list: &'l ArrayList[T], value: u64) -> u32 effects(foreign);
extern "c" fn ak_std_array_list_reserve['l, 'a, T: Scalar](list: &'l mut ArrayList[T], allocator: &'a Allocator, capacity: u32) -> u32 effects(allocate, foreign);
extern "c" fn ak_std_array_list_append['l, 'a, T: Scalar](list: &'l mut ArrayList[T], allocator: &'a Allocator, value: u64) -> u32 effects(allocate, foreign);
extern "c" fn ak_std_array_list_insert['l, 'a, T: Scalar](list: &'l mut ArrayList[T], allocator: &'a Allocator, index: u32, value: u64) -> u32 effects(allocate, foreign);
extern "c" fn ak_std_array_list_get['l, 'out, T: Scalar](list: &'l ArrayList[T], index: u32, output: &'out mut u64) -> u32 effects(foreign);
extern "c" fn ak_std_array_list_pop['l, 'out, T: Scalar](list: &'l mut ArrayList[T], output: &'out mut u64) -> u32 effects(foreign);
extern "c" fn ak_std_array_list_ordered_remove['l, 'out, T: Scalar](list: &'l mut ArrayList[T], index: u32, output: &'out mut u64) -> u32 effects(foreign);

pub fn empty_array_list[T: Scalar]() -> own ArrayList[T] effects(foreign) {
    return unsafe { ak_std_empty_array_list[T]() };
}

pub fn release_array_list[T: Scalar](resource: own ArrayList[T]) -> unit effects(foreign, release) {
    unsafe { ak_std_release_array_list(move(resource)) };
    return unit;
}

pub fn array_list_len['l, T: Scalar](list: &'l ArrayList[T]) -> u32 effects(foreign) {
    return unsafe { ak_std_array_list_len(list) };
}

pub fn array_list_capacity['l, T: Scalar](list: &'l ArrayList[T]) -> u32 effects(foreign) {
    return unsafe { ak_std_array_list_capacity(list) };
}

pub fn array_list_clear['l, T: Scalar](list: &'l mut ArrayList[T]) -> unit effects(foreign) {
    unsafe { ak_std_array_list_clear(move(list)) };
    return unit;
}

pub fn array_list_sort['l, T: Scalar](list: &'l mut ArrayList[T]) -> unit effects(foreign) {
    unsafe { ak_std_array_list_sort(move(list)) };
    return unit;
}

pub fn array_list_lower_bound['l, T: Scalar](list: &'l ArrayList[T], value: T) -> u32 effects(foreign) {
    return unsafe { ak_std_array_list_lower_bound(list, primitive_pack_scalar[T](value)) };
}

pub fn array_list_reserve['l, 'a, T: Scalar](list: &'l mut ArrayList[T], allocator: &'a Allocator, capacity: u32) -> bool effects(allocate, foreign) {
    return primitive_eq_u32(unsafe { ak_std_array_list_reserve(move(list), allocator, capacity) }, 0);
}

pub fn array_list_append['l, 'a, T: Scalar](list: &'l mut ArrayList[T], allocator: &'a Allocator, value: T) -> bool effects(allocate, foreign) {
    return primitive_eq_u32(unsafe { ak_std_array_list_append(move(list), allocator, primitive_pack_scalar[T](value)) }, 0);
}

pub fn array_list_insert['l, 'a, T: Scalar](list: &'l mut ArrayList[T], allocator: &'a Allocator, index: u32, value: T) -> bool effects(allocate, foreign) {
    return primitive_eq_u32(unsafe { ak_std_array_list_insert(move(list), allocator, index, primitive_pack_scalar[T](value)) }, 0);
}

pub fn array_list_get['l, 'o, T: Scalar](list: &'l ArrayList[T], index: u32, output: &'o mut T) -> bool effects(foreign) {
    var raw_output = 0u64;
    let status = unsafe { ak_std_array_list_get(list, index, borrow_mut(raw_output)) };
    if primitive_eq_u32(status, 0) {
        *output = primitive_unpack_scalar[T](raw_output);
        return true;
    } else {
        return false;
    }
}

pub fn array_list_pop['l, 'o, T: Scalar](list: &'l mut ArrayList[T], output: &'o mut T) -> bool effects(foreign) {
    var raw_output = 0u64;
    let status = unsafe { ak_std_array_list_pop(move(list), borrow_mut(raw_output)) };
    if primitive_eq_u32(status, 0) {
        *output = primitive_unpack_scalar[T](raw_output);
        return true;
    } else {
        return false;
    }
}

pub fn array_list_ordered_remove['l, 'o, T: Scalar](list: &'l mut ArrayList[T], index: u32, output: &'o mut T) -> bool effects(foreign) {
    var raw_output = 0u64;
    let status = unsafe { ak_std_array_list_ordered_remove(move(list), index, borrow_mut(raw_output)) };
    if primitive_eq_u32(status, 0) {
        *output = primitive_unpack_scalar[T](raw_output);
        return true;
    } else {
        return false;
    }
}

extern "c" fn ak_std_empty_hash_map[K: Scalar, V: Scalar]() -> own HashMap[K, V] effects(foreign);
extern "c" fn ak_std_release_hash_map[K: Scalar, V: Scalar](resource: own HashMap[K, V]) -> unit effects(foreign, release);
extern "c" fn ak_std_hash_map_len['m, K: Scalar, V: Scalar](map: &'m HashMap[K, V]) -> u32 effects(foreign);
extern "c" fn ak_std_hash_map_reserve['m, 'a, K: Scalar, V: Scalar](map: &'m mut HashMap[K, V], allocator: &'a Allocator, capacity: u32) -> u32 effects(allocate, foreign);
extern "c" fn ak_std_hash_map_put['m, 'a, K: Scalar, V: Scalar](map: &'m mut HashMap[K, V], allocator: &'a Allocator, key: u64, value: u64) -> u32 effects(allocate, foreign);
extern "c" fn ak_std_hash_map_get['m, 'out, K: Scalar, V: Scalar](map: &'m HashMap[K, V], key: u64, output: &'out mut u64) -> u32 effects(foreign);
extern "c" fn ak_std_hash_map_remove['m, K: Scalar, V: Scalar](map: &'m mut HashMap[K, V], key: u64) -> u32 effects(foreign);
extern "c" fn ak_std_hash_map_next['m, 'c, 'out, K: Scalar, V: Scalar](map: &'m HashMap[K, V], cursor: &'c mut u32, key: &'out mut u64, value: &'out mut u64) -> u32 effects(foreign);

pub fn empty_hash_map[K: Scalar, V: Scalar]() -> own HashMap[K, V] effects(foreign) {
    return unsafe { ak_std_empty_hash_map[K, V]() };
}

pub fn release_hash_map[K: Scalar, V: Scalar](resource: own HashMap[K, V]) -> unit effects(foreign, release) {
    unsafe { ak_std_release_hash_map(move(resource)) };
    return unit;
}

pub fn hash_map_len['m, K: Scalar, V: Scalar](map: &'m HashMap[K, V]) -> u32 effects(foreign) {
    return unsafe { ak_std_hash_map_len(map) };
}

pub fn hash_map_reserve['m, 'a, K: Scalar, V: Scalar](map: &'m mut HashMap[K, V], allocator: &'a Allocator, capacity: u32) -> bool effects(allocate, foreign) {
    return primitive_eq_u32(unsafe { ak_std_hash_map_reserve(move(map), allocator, capacity) }, 0);
}

pub fn hash_map_put['m, 'a, K: Scalar, V: Scalar](map: &'m mut HashMap[K, V], allocator: &'a Allocator, key: K, value: V) -> bool effects(allocate, foreign) {
    return primitive_eq_u32(unsafe { ak_std_hash_map_put(move(map), allocator, primitive_pack_scalar[K](key), primitive_pack_scalar[V](value)) }, 0);
}

pub fn hash_map_get['m, 'o, K: Scalar, V: Scalar](map: &'m HashMap[K, V], key: K, output: &'o mut V) -> bool effects(foreign) {
    var raw_output = 0u64;
    let status = unsafe { ak_std_hash_map_get(map, primitive_pack_scalar[K](key), borrow_mut(raw_output)) };
    if primitive_eq_u32(status, 0) {
        *output = primitive_unpack_scalar[V](raw_output);
        return true;
    } else {
        return false;
    }
}

pub fn hash_map_remove['m, K: Scalar, V: Scalar](map: &'m mut HashMap[K, V], key: K) -> bool effects(foreign) {
    return primitive_eq_u32(unsafe { ak_std_hash_map_remove(move(map), primitive_pack_scalar[K](key)) }, 0);
}

pub fn hash_map_next['m, 'c, 'k, 'v, K: Scalar, V: Scalar](map: &'m HashMap[K, V], cursor: &'c mut u32, key: &'k mut K, value: &'v mut V) -> bool effects(foreign) {
    var raw_key = 0u64;
    var raw_value = 0u64;
    let status = unsafe { ak_std_hash_map_next(map, move(cursor), borrow_mut(raw_key), borrow_mut(raw_value)) };
    if primitive_eq_u32(status, 0) {
        *key = primitive_unpack_scalar[K](raw_key);
        *value = primitive_unpack_scalar[V](raw_value);
        return true;
    } else {
        return false;
    }
}

extern "c" fn ak_std_empty_string_hash_map[V: Scalar]() -> own StringHashMap[V] effects(foreign);
extern "c" fn ak_std_release_string_hash_map[V: Scalar](resource: own StringHashMap[V]) -> unit effects(foreign, release);
extern "c" fn ak_std_string_hash_map_len['m, V: Scalar](map: &'m StringHashMap[V]) -> u32 effects(foreign);
extern "c" fn ak_std_string_hash_map_reserve['m, 'a, V: Scalar](map: &'m mut StringHashMap[V], allocator: &'a Allocator, capacity: u32) -> u32 effects(allocate, foreign);
extern "c" fn ak_std_string_hash_map_put['m, 'a, 'k, V: Scalar](map: &'m mut StringHashMap[V], allocator: &'a Allocator, key: &'k ByteBuffer, value: u64) -> u32 effects(allocate, foreign);
extern "c" fn ak_std_string_hash_map_get['m, 'k, 'out, V: Scalar](map: &'m StringHashMap[V], key: &'k ByteBuffer, output: &'out mut u64) -> u32 effects(foreign);
extern "c" fn ak_std_string_hash_map_remove['m, 'k, V: Scalar](map: &'m mut StringHashMap[V], key: &'k ByteBuffer) -> u32 effects(foreign, release);
extern "c" fn ak_std_string_hash_map_next['m, 'c, 'k, 'a, 'out, V: Scalar](map: &'m StringHashMap[V], cursor: &'c mut u32, key: &'k mut ByteBuffer, allocator: &'a Allocator, value: &'out mut u64) -> u32 effects(allocate, foreign);

pub fn empty_string_hash_map[V: Scalar]() -> own StringHashMap[V] effects(foreign) {
    return unsafe { ak_std_empty_string_hash_map[V]() };
}

pub fn release_string_hash_map[V: Scalar](resource: own StringHashMap[V]) -> unit effects(foreign, release) {
    unsafe { ak_std_release_string_hash_map(move(resource)) };
    return unit;
}

pub fn string_hash_map_len['m, V: Scalar](map: &'m StringHashMap[V]) -> u32 effects(foreign) {
    return unsafe { ak_std_string_hash_map_len(map) };
}

pub fn string_hash_map_reserve['m, 'a, V: Scalar](map: &'m mut StringHashMap[V], allocator: &'a Allocator, capacity: u32) -> bool effects(allocate, foreign) {
    return primitive_eq_u32(unsafe { ak_std_string_hash_map_reserve(move(map), allocator, capacity) }, 0);
}

pub fn string_hash_map_put['m, 'a, 'k, V: Scalar](map: &'m mut StringHashMap[V], allocator: &'a Allocator, key: &'k ByteBuffer, value: V) -> bool effects(allocate, foreign) {
    return primitive_eq_u32(unsafe { ak_std_string_hash_map_put(move(map), allocator, key, primitive_pack_scalar[V](value)) }, 0);
}

pub fn string_hash_map_get['m, 'k, 'o, V: Scalar](map: &'m StringHashMap[V], key: &'k ByteBuffer, output: &'o mut V) -> bool effects(foreign) {
    var raw_output = 0u64;
    let status = unsafe { ak_std_string_hash_map_get(map, key, borrow_mut(raw_output)) };
    if primitive_eq_u32(status, 0) {
        *output = primitive_unpack_scalar[V](raw_output);
        return true;
    } else {
        return false;
    }
}

pub fn string_hash_map_remove['m, 'k, V: Scalar](map: &'m mut StringHashMap[V], key: &'k ByteBuffer) -> bool effects(foreign, release) {
    return primitive_eq_u32(unsafe { ak_std_string_hash_map_remove(move(map), key) }, 0);
}

pub fn string_hash_map_next['m, 'c, 'k, 'a, 'v, V: Scalar](map: &'m StringHashMap[V], cursor: &'c mut u32, key: &'k mut ByteBuffer, allocator: &'a Allocator, value: &'v mut V) -> StringHashMapNext effects(allocate, foreign) {
    var raw_value = 0u64;
    let status = unsafe { ak_std_string_hash_map_next(map, move(cursor), move(key), allocator, borrow_mut(raw_value)) };
    if primitive_eq_u32(status, 0) {
        *value = primitive_unpack_scalar[V](raw_value);
        return StringHashMapNext::Entry;
    }
    if primitive_eq_u32(status, 1) {
        return StringHashMapNext::End;
    } else {
        return StringHashMapNext::AllocationFailed;
    }
}

extern "c" fn ak_std_array_list_set['l, T: Scalar](list: &'l mut ArrayList[T], index: u32, value: u64) -> u32 effects(foreign);
pub fn array_list_set['l, T: Scalar](list: &'l mut ArrayList[T], index: u32, value: T) -> bool effects(foreign) {
    return primitive_eq_u32(unsafe { ak_std_array_list_set(move(list), index, primitive_pack_scalar[T](value)) }, 0);
}

extern "c" fn ak_std_array_list_truncate['l, T: Scalar](list: &'l mut ArrayList[T], length: u32) -> unit effects(foreign);
pub fn array_list_truncate['l, T: Scalar](list: &'l mut ArrayList[T], length: u32) -> unit effects(foreign) {
    unsafe { ak_std_array_list_truncate(move(list), length) };
    return unit;
}

extern "c" fn ak_std_array_list_reverse['l, T: Scalar](list: &'l mut ArrayList[T]) -> unit effects(foreign);
pub fn array_list_reverse['l, T: Scalar](list: &'l mut ArrayList[T]) -> unit effects(foreign) {
    unsafe { ak_std_array_list_reverse(move(list)) };
    return unit;
}

extern "c" fn ak_std_array_list_swap_remove['l, 'o, T: Scalar](list: &'l mut ArrayList[T], index: u32, value: &'o mut u64) -> u32 effects(foreign);
pub fn array_list_swap_remove['l, 'o, T: Scalar](list: &'l mut ArrayList[T], index: u32, value: &'o mut T) -> bool effects(foreign) {
    var bits = 0u64;
    if primitive_eq_u32(unsafe { ak_std_array_list_swap_remove(move(list), index, borrow_mut(bits)) }, 0) {
        *value = primitive_unpack_scalar[T](bits);
        return true;
    }
    return false;
}

extern "c" fn ak_std_array_list_extend['l, 'a, 's, T: Scalar](list: &'l mut ArrayList[T], allocator: &'a Allocator, source: &'s ArrayList[T]) -> u32 effects(allocate, foreign);
pub fn array_list_extend['l, 'a, 's, T: Scalar](list: &'l mut ArrayList[T], allocator: &'a Allocator, source: &'s ArrayList[T]) -> bool effects(allocate, foreign) {
    return primitive_eq_u32(unsafe { ak_std_array_list_extend(move(list), allocator, source) }, 0);
}

extern "c" fn ak_std_hash_map_capacity['m, K: Scalar, V: Scalar](map: &'m HashMap[K, V]) -> u32 effects(foreign);
pub fn hash_map_capacity['m, K: Scalar, V: Scalar](map: &'m HashMap[K, V]) -> u32 effects(foreign) {
    return unsafe { ak_std_hash_map_capacity(map) };
}

extern "c" fn ak_std_hash_map_clear['m, K: Scalar, V: Scalar](map: &'m mut HashMap[K, V]) -> unit effects(foreign);
pub fn hash_map_clear['m, K: Scalar, V: Scalar](map: &'m mut HashMap[K, V]) -> unit effects(foreign) {
    unsafe { ak_std_hash_map_clear(move(map)) };
    return unit;
}

extern "c" fn ak_std_hash_map_contains['m, K: Scalar, V: Scalar](map: &'m HashMap[K, V], key: u64) -> u32 effects(foreign);
pub fn hash_map_contains['m, K: Scalar, V: Scalar](map: &'m HashMap[K, V], key: K) -> bool effects(foreign) {
    return primitive_eq_u32(unsafe { ak_std_hash_map_contains(map, primitive_pack_scalar[K](key)) }, 0);
}

extern "c" fn ak_std_string_hash_map_capacity['m, V: Scalar](map: &'m StringHashMap[V]) -> u32 effects(foreign);
pub fn string_hash_map_capacity['m, V: Scalar](map: &'m StringHashMap[V]) -> u32 effects(foreign) {
    return unsafe { ak_std_string_hash_map_capacity(map) };
}

extern "c" fn ak_std_string_hash_map_clear['m, V: Scalar](map: &'m mut StringHashMap[V]) -> unit effects(foreign, release);
pub fn string_hash_map_clear['m, V: Scalar](map: &'m mut StringHashMap[V]) -> unit effects(foreign, release) {
    unsafe { ak_std_string_hash_map_clear(move(map)) };
    return unit;
}

extern "c" fn ak_std_string_hash_map_contains['m, 'k, V: Scalar](map: &'m StringHashMap[V], key: &'k ByteBuffer) -> u32 effects(foreign);
pub fn string_hash_map_contains['m, 'k, V: Scalar](map: &'m StringHashMap[V], key: &'k ByteBuffer) -> bool effects(foreign) {
    return primitive_eq_u32(unsafe { ak_std_string_hash_map_contains(map, key) }, 0);
}

extern "c" fn ak_std_empty_hash_set[T: Scalar]() -> own HashSet[T] effects(foreign);
pub fn empty_hash_set[T: Scalar]() -> own HashSet[T] effects(foreign) {
    return unsafe { ak_std_empty_hash_set[T]() };
}

extern "c" fn ak_std_release_hash_set[T: Scalar](resource: own HashSet[T]) -> unit effects(foreign, release);
pub fn release_hash_set[T: Scalar](resource: own HashSet[T]) -> unit effects(foreign, release) {
    unsafe { ak_std_release_hash_set(move(resource)) };
    return unit;
}

extern "c" fn ak_std_hash_set_len['l, T: Scalar](container: &'l HashSet[T]) -> u32 effects(foreign);
pub fn hash_set_len['l, T: Scalar](container: &'l HashSet[T]) -> u32 effects(foreign) {
    return unsafe { ak_std_hash_set_len(container) };
}

extern "c" fn ak_std_empty_deque[T: Scalar]() -> own Deque[T] effects(foreign);
pub fn empty_deque[T: Scalar]() -> own Deque[T] effects(foreign) {
    return unsafe { ak_std_empty_deque[T]() };
}

extern "c" fn ak_std_release_deque[T: Scalar](resource: own Deque[T]) -> unit effects(foreign, release);
pub fn release_deque[T: Scalar](resource: own Deque[T]) -> unit effects(foreign, release) {
    unsafe { ak_std_release_deque(move(resource)) };
    return unit;
}

extern "c" fn ak_std_deque_len['l, T: Scalar](container: &'l Deque[T]) -> u32 effects(foreign);
pub fn deque_len['l, T: Scalar](container: &'l Deque[T]) -> u32 effects(foreign) {
    return unsafe { ak_std_deque_len(container) };
}

extern "c" fn ak_std_empty_binary_heap[T: Scalar]() -> own BinaryHeap[T] effects(foreign);
pub fn empty_binary_heap[T: Scalar]() -> own BinaryHeap[T] effects(foreign) {
    return unsafe { ak_std_empty_binary_heap[T]() };
}

extern "c" fn ak_std_release_binary_heap[T: Scalar](resource: own BinaryHeap[T]) -> unit effects(foreign, release);
pub fn release_binary_heap[T: Scalar](resource: own BinaryHeap[T]) -> unit effects(foreign, release) {
    unsafe { ak_std_release_binary_heap(move(resource)) };
    return unit;
}

extern "c" fn ak_std_binary_heap_len['l, T: Scalar](container: &'l BinaryHeap[T]) -> u32 effects(foreign);
pub fn binary_heap_len['l, T: Scalar](container: &'l BinaryHeap[T]) -> u32 effects(foreign) {
    return unsafe { ak_std_binary_heap_len(container) };
}

extern "c" fn ak_std_hash_set_insert['l, 'a, T: Scalar](set: &'l mut HashSet[T], allocator: &'a Allocator, value: u64) -> u32 effects(allocate, foreign);
pub fn hash_set_insert['l, 'a, T: Scalar](set: &'l mut HashSet[T], allocator: &'a Allocator, value: T) -> bool effects(allocate, foreign) {
    return primitive_eq_u32(unsafe { ak_std_hash_set_insert(move(set), allocator, primitive_pack_scalar[T](value)) }, 0);
}

extern "c" fn ak_std_hash_set_remove['l, T: Scalar](set: &'l mut HashSet[T], value: u64) -> u32 effects(foreign);
pub fn hash_set_remove['l, T: Scalar](set: &'l mut HashSet[T], value: T) -> bool effects(foreign) {
    return primitive_eq_u32(unsafe { ak_std_hash_set_remove(move(set), primitive_pack_scalar[T](value)) }, 0);
}

extern "c" fn ak_std_hash_set_contains['l, T: Scalar](set: &'l HashSet[T], value: u64) -> u32 effects(foreign);
pub fn hash_set_contains['l, T: Scalar](set: &'l HashSet[T], value: T) -> bool effects(foreign) {
    return primitive_eq_u32(unsafe { ak_std_hash_set_contains(set, primitive_pack_scalar[T](value)) }, 0);
}

extern "c" fn ak_std_hash_set_union['l, 'a, 'x, 'y, T: Scalar](result: &'l mut HashSet[T], allocator: &'a Allocator, left: &'x HashSet[T], right: &'y HashSet[T]) -> u32 effects(allocate, foreign, release);
pub fn hash_set_union['l, 'a, 'x, 'y, T: Scalar](result: &'l mut HashSet[T], allocator: &'a Allocator, left: &'x HashSet[T], right: &'y HashSet[T]) -> bool effects(allocate, foreign, release) {
    return primitive_eq_u32(unsafe { ak_std_hash_set_union(move(result), allocator, left, right) }, 0);
}

extern "c" fn ak_std_hash_set_intersection['l, 'a, 'x, 'y, T: Scalar](result: &'l mut HashSet[T], allocator: &'a Allocator, left: &'x HashSet[T], right: &'y HashSet[T]) -> u32 effects(allocate, foreign, release);
pub fn hash_set_intersection['l, 'a, 'x, 'y, T: Scalar](result: &'l mut HashSet[T], allocator: &'a Allocator, left: &'x HashSet[T], right: &'y HashSet[T]) -> bool effects(allocate, foreign, release) {
    return primitive_eq_u32(unsafe { ak_std_hash_set_intersection(move(result), allocator, left, right) }, 0);
}

extern "c" fn ak_std_hash_set_difference['l, 'a, 'x, 'y, T: Scalar](result: &'l mut HashSet[T], allocator: &'a Allocator, left: &'x HashSet[T], right: &'y HashSet[T]) -> u32 effects(allocate, foreign, release);
pub fn hash_set_difference['l, 'a, 'x, 'y, T: Scalar](result: &'l mut HashSet[T], allocator: &'a Allocator, left: &'x HashSet[T], right: &'y HashSet[T]) -> bool effects(allocate, foreign, release) {
    return primitive_eq_u32(unsafe { ak_std_hash_set_difference(move(result), allocator, left, right) }, 0);
}

extern "c" fn ak_std_deque_push_front['l, 'a, T: Scalar](deque: &'l mut Deque[T], allocator: &'a Allocator, value: u64) -> u32 effects(allocate, foreign);
pub fn deque_push_front['l, 'a, T: Scalar](deque: &'l mut Deque[T], allocator: &'a Allocator, value: T) -> bool effects(allocate, foreign) {
    return primitive_eq_u32(unsafe { ak_std_deque_push_front(move(deque), allocator, primitive_pack_scalar[T](value)) }, 0);
}

extern "c" fn ak_std_deque_pop_front['l, 'o, T: Scalar](deque: &'l mut Deque[T], value: &'o mut u64) -> u32 effects(foreign);
pub fn deque_pop_front['l, 'o, T: Scalar](deque: &'l mut Deque[T], value: &'o mut T) -> bool effects(foreign) {
    var bits = 0u64;
    if primitive_eq_u32(unsafe { ak_std_deque_pop_front(move(deque), borrow_mut(bits)) }, 0) {
        *value = primitive_unpack_scalar[T](bits);
        return true;
    }
    return false;
}

extern "c" fn ak_std_deque_push_back['l, 'a, T: Scalar](deque: &'l mut Deque[T], allocator: &'a Allocator, value: u64) -> u32 effects(allocate, foreign);
pub fn deque_push_back['l, 'a, T: Scalar](deque: &'l mut Deque[T], allocator: &'a Allocator, value: T) -> bool effects(allocate, foreign) {
    return primitive_eq_u32(unsafe { ak_std_deque_push_back(move(deque), allocator, primitive_pack_scalar[T](value)) }, 0);
}

extern "c" fn ak_std_deque_pop_back['l, 'o, T: Scalar](deque: &'l mut Deque[T], value: &'o mut u64) -> u32 effects(foreign);
pub fn deque_pop_back['l, 'o, T: Scalar](deque: &'l mut Deque[T], value: &'o mut T) -> bool effects(foreign) {
    var bits = 0u64;
    if primitive_eq_u32(unsafe { ak_std_deque_pop_back(move(deque), borrow_mut(bits)) }, 0) {
        *value = primitive_unpack_scalar[T](bits);
        return true;
    }
    return false;
}

extern "c" fn ak_std_binary_heap_push['l, 'a, T: Scalar](heap: &'l mut BinaryHeap[T], allocator: &'a Allocator, priority: u64, value: u64) -> u32 effects(allocate, foreign);
pub fn binary_heap_push['l, 'a, T: Scalar](heap: &'l mut BinaryHeap[T], allocator: &'a Allocator, priority: u64, value: T) -> bool effects(allocate, foreign) {
    return primitive_eq_u32(unsafe { ak_std_binary_heap_push(move(heap), allocator, priority, primitive_pack_scalar[T](value)) }, 0);
}

extern "c" fn ak_std_binary_heap_peek['l, 'p, 'o, T: Scalar](heap: &'l BinaryHeap[T], priority: &'p mut u64, value: &'o mut u64) -> u32 effects(foreign);
pub fn binary_heap_peek['l, 'p, 'o, T: Scalar](heap: &'l BinaryHeap[T], priority: &'p mut u64, value: &'o mut T) -> bool effects(foreign) {
    var bits = 0u64;
    if primitive_eq_u32(unsafe { ak_std_binary_heap_peek(heap, move(priority), borrow_mut(bits)) }, 0) {
        *value = primitive_unpack_scalar[T](bits);
        return true;
    }
    return false;
}

extern "c" fn ak_std_binary_heap_pop['l, 'p, 'o, T: Scalar](heap: &'l mut BinaryHeap[T], priority: &'p mut u64, value: &'o mut u64) -> u32 effects(foreign);
pub fn binary_heap_pop['l, 'p, 'o, T: Scalar](heap: &'l mut BinaryHeap[T], priority: &'p mut u64, value: &'o mut T) -> bool effects(foreign) {
    var bits = 0u64;
    if primitive_eq_u32(unsafe { ak_std_binary_heap_pop(move(heap), move(priority), borrow_mut(bits)) }, 0) {
        *value = primitive_unpack_scalar[T](bits);
        return true;
    }
    return false;
}
