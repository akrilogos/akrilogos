use crate::span::Span;
use crate::span::contains;
use crate::span::push_spanned;
use crate::span::span;
use std::collections::array_list_append;
use std::collections::array_list_get;
use std::collections::array_list_len;
use std::collections::array_list_reserve;
use std::collections::array_list_set;
use std::math::div_exact_u32;
use std::num::eq_u32;
use std::num::wrapping_mul_u32;

// IDs are zero-based indices in an append-only arena. They survive growth.
// Names and literals refer to the original bytes through the node's span.
pub enum NodeId { Id(u32), None }

pub enum NodeKind {
    Program,
    Module,
    Import,
    Enum,
    Variant,
    Function,
    Parameter,
    Type,
    Block,
    Binding,
    Assign,
    Return,
    If,
    Match,
    Call,
    Name,
    Literal,
    Invalid,
}

fn code(kind: NodeKind) -> u32 {
    match kind {
        .Program { return 1; }
        .Module { return 2; }
        .Import { return 3; }
        .Enum { return 4; }
        .Variant { return 5; }
        .Function { return 6; }
        .Parameter { return 7; }
        .Type { return 8; }
        .Block { return 9; }
        .Binding { return 10; }
        .Assign { return 11; }
        .Return { return 12; }
        .If { return 13; }
        .Match { return 14; }
        .Call { return 15; }
        .Name { return 16; }
        .Literal { return 17; }
        .Invalid { return 0; }
    }
}

// Each record has eight words. The spanned header is followed by parent,
// first child, last child and next sibling. No valid ID can be 0xffff_ffff.
pub fn node_count['n](nodes: &'n ArrayList[u32]) -> u32 effects(foreign) {
    match div_exact_u32(array_list_len(nodes), 8) {
        .Value(count) { return count; }
        .DivisionByZero { return 0; }
        .UnexpectedRemainder { return 0; }
    }
}

pub fn push_node['n, 'a](nodes: &'n mut ArrayList[u32], allocator: &'a Allocator, kind: NodeKind, location: Span) -> NodeId effects(allocate, foreign) {
    let id = node_count(borrow(nodes));
    let size = array_list_len(borrow(nodes));
    let capacity = add_wrapping_u32(size, 8);
    if kind is .Invalid or location is .Invalid or less_u32(capacity, size)
        or !eq_u32(size, wrapping_mul_u32(id, 8)) { return NodeId::None; }
    if !array_list_reserve(borrow_mut(nodes), allocator, capacity)
        or !push_spanned(borrow_mut(nodes), allocator, code(kind), location) {
        return NodeId::None;
    }
    comptime for i in 0..4 {
        if !array_list_append(borrow_mut(nodes), allocator, 0xffff_ffff) { return NodeId::None; }
    }
    return NodeId::Id(id);
}

fn index(node: NodeId) -> u32 {
    match node {
        .Id(id) { return id; }
        .None { return 0xffff_ffff; }
    }
}

fn slot(id: u32, field: u32) -> u32 {
    return add_wrapping_u32(wrapping_mul_u32(id, 8), field);
}

fn read_field['n](nodes: &'n ArrayList[u32], id: u32, field: u32) -> u32 effects(foreign) {
    var value = 0;
    if less_u32(id, node_count(nodes)) and array_list_get(nodes, slot(id, field), borrow_mut(value)) {
        return value;
    }
    return 0xffff_ffff;
}

pub fn node_kind['n](nodes: &'n ArrayList[u32], node: NodeId) -> NodeKind effects(foreign) {
    let tag = read_field(nodes, index(node), 0);
    if eq_u32(tag, 1) { return NodeKind::Program; }
    if eq_u32(tag, 2) { return NodeKind::Module; }
    if eq_u32(tag, 3) { return NodeKind::Import; }
    if eq_u32(tag, 4) { return NodeKind::Enum; }
    if eq_u32(tag, 5) { return NodeKind::Variant; }
    if eq_u32(tag, 6) { return NodeKind::Function; }
    if eq_u32(tag, 7) { return NodeKind::Parameter; }
    if eq_u32(tag, 8) { return NodeKind::Type; }
    if eq_u32(tag, 9) { return NodeKind::Block; }
    if eq_u32(tag, 10) { return NodeKind::Binding; }
    if eq_u32(tag, 11) { return NodeKind::Assign; }
    if eq_u32(tag, 12) { return NodeKind::Return; }
    if eq_u32(tag, 13) { return NodeKind::If; }
    if eq_u32(tag, 14) { return NodeKind::Match; }
    if eq_u32(tag, 15) { return NodeKind::Call; }
    if eq_u32(tag, 16) { return NodeKind::Name; }
    if eq_u32(tag, 17) { return NodeKind::Literal; }
    return NodeKind::Invalid;
}

pub fn node_span['n](nodes: &'n ArrayList[u32], node: NodeId) -> Span effects(foreign) {
    let id = index(node);
    if !less_u32(id, node_count(nodes)) { return Span::Invalid; }
    return span(read_field(nodes, id, 1), read_field(nodes, id, 2), read_field(nodes, id, 3));
}

fn link['n](nodes: &'n ArrayList[u32], node: NodeId, field: u32) -> NodeId effects(foreign) {
    let id = read_field(nodes, index(node), field);
    if less_u32(id, node_count(nodes)) { return NodeId::Id(id); }
    return NodeId::None;
}

pub fn parent['n](nodes: &'n ArrayList[u32], node: NodeId) -> NodeId effects(foreign) {
    return link(nodes, node, 4);
}

pub fn first_child['n](nodes: &'n ArrayList[u32], node: NodeId) -> NodeId effects(foreign) {
    return link(nodes, node, 5);
}

pub fn next_sibling['n](nodes: &'n ArrayList[u32], node: NodeId) -> NodeId effects(foreign) {
    return link(nodes, node, 7);
}

// Build bottom-up. A child must predate its parent, so cycles are impossible.
// Children iterate in attachment order, independent of their allocation order.
pub fn append_child['n](nodes: &'n mut ArrayList[u32], owner: NodeId, child: NodeId) -> bool effects(foreign) {
    let p = index(owner);
    let c = index(child);
    if !less_u32(c, p) or !less_u32(p, node_count(borrow(nodes))) { return false; }
    if parent(borrow(nodes), child) is .Id
        or !contains(node_span(borrow(nodes), owner), node_span(borrow(nodes), child)) {
        return false;
    }
    let last = read_field(borrow(nodes), p, 6);
    let tail = if eq_u32(last, 0xffff_ffff) { slot(p, 5) } else { slot(last, 7) };
    return array_list_set(borrow_mut(nodes), tail, c)
        and array_list_set(borrow_mut(nodes), slot(p, 6), c)
        and array_list_set(borrow_mut(nodes), slot(c, 4), p);
}
