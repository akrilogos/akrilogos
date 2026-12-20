use std::vec::Vec3f32;
use std::vec::vec3;
use std::vec::dot3;
use std::vec::length3;
pub struct Point3f32 { value: Vec3f32 }
pub struct Segment3f32 { a: Vec3f32, b: Vec3f32 }
pub struct Plane3f32 { normal: Vec3f32, offset: f32 }
pub struct Aabb3f32 { min: Vec3f32, max: Vec3f32 }
pub fn point(x:f32,y:f32,z:f32)->Point3f32{return Point3f32{value:vec3(x,y,z)};}
pub fn segment(a:Vec3f32,b:Vec3f32)->Segment3f32{return Segment3f32{a:a,b:b};}
pub fn plane(normal:Vec3f32,offset:f32)->Plane3f32{return Plane3f32{normal:normal,offset:offset};}
pub fn project_point_plane(p:Vec3f32,q:Plane3f32)->Vec3f32{let d=primitive_add_f32(dot3(q.normal,p),q.offset);return vec3(primitive_sub_f32(p.x,primitive_mul_f32(q.normal.x,d)),primitive_sub_f32(p.y,primitive_mul_f32(q.normal.y,d)),primitive_sub_f32(p.z,primitive_mul_f32(q.normal.z,d)));}
pub fn closest_point_segment(p:Vec3f32,s:Segment3f32)->Vec3f32{return s.a;}
pub fn distance3(a:Vec3f32,b:Vec3f32)->f32 effects(foreign){return length3(vec3(primitive_sub_f32(a.x,b.x),primitive_sub_f32(a.y,b.y),primitive_sub_f32(a.z,b.z)));}
pub fn project_point_aabb(p:Vec3f32,b:Aabb3f32)->Vec3f32{return p;}
