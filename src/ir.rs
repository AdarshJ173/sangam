//! The compiler's internal form: SSA with block parameters. Values are instruction indexes.

pub type V = u32;
pub type B = u32;
pub const NONE: V = u32::MAX;

/// Register class of a value: integer, scalar float, 8 lanes, or an 8-bit lane mask.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cl {
    I,
    F,
    V,
    M,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CC {
    Eq, Ne, Lt, Le, Gt, Ge, UGe, ULt,
}
impl CC {
    pub fn swap(self) -> CC {
        match self { CC::Lt => CC::Gt, CC::Le => CC::Ge, CC::Gt => CC::Lt, CC::Ge => CC::Le, c => c }
    }
}

/// What a load or store may touch. Different kinds never overlap.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mem {
    /// Array and map headers.
    Hdr,
    /// Array elements holding ints and bools / floats / pointers (and anything mixed).
    I,
    F,
    P,
    /// Map entries, record buffers.
    Any,
    /// The function's own frame, flow environments, accumulator blocks.
    Own,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Op {
    ConstI, ConstF,
    /// Block or function parameter.
    Param,
    Add, Sub, Mul, And, Or, Xor, Shl, Sar, Shr, Neg,
    /// These stop the program (trap `imm`) on overflow.
    AddT, SubT, MulT, NegT,
    /// Trap `imm` on zero (and on the one overflowing case).
    Div, Rem,
    /// High half of a signed 128-bit product.
    MulHi,
    ICmp(CC), FCmp(CC),
    FAdd, FSub, FMul, FDiv, FSqrt, FMin, FMax, FAbs, FNeg,
    /// 0 nearest-even, 1 down, 2 up, 3 toward zero.
    FRound(u8),
    I2F, F2I,
    /// Same bits, other register class.
    BitsF, BitsI,
    /// a + b * scale + imm. `u8` is the scale (0: no index), `bool`: one byte wide.
    Load(Mem, u8, bool),
    /// Store c at a + b * scale + imm.
    Store(Mem, u8, bool),
    /// Traps `imm` unless a < b (unsigned); the value is `a`.
    Bounds,
    /// Address of `imm` bytes into the frame's scratch area.
    Frame,
    CtxLoad, CtxStore,
    /// a ? b : c, on integers or floats.
    Select,
    /// Runtime function at address `imm`; arguments in the pool. `bool`: may stop the program.
    CallRt(bool),
    /// Compiled function number `imm`.
    Call,
    /// Extra results of the last `Call`, by index within the class.
    Ret(u8),
    // --- 8 lanes ---
    /// Same number in every lane.
    Splat,
    /// a + 8 * imm, and the next seven numbers.
    Iota,
    /// Lane-wise compare giving a mask, off outside mask c if there is one.
    VICmp(CC), VFCmp(CC),
    /// `MAndNot` is !a & b.
    MAnd, MOr, MXor, MAndNot, MNot,
    /// The low 8 bits of an int as a mask.
    MOf,
    /// 1 if any lane is on.
    MAny,
    /// Lanes whose sign bit is set.
    VSign,
    /// mask c ? a : b
    Blend,
    /// a + b (or a | b) where mask c is on, a elsewhere.
    AddM, OrM,
    /// Any bitwise function of a, b, c, as vpternlogq's table `imm`.
    Tern,
    IMax, IMin,
    /// All lanes brought together: 0 add, 1 max, 2 min, 3 float max, 4 float min, 5 or, 6 and.
    VRed(u8),
    /// a plus each lane of b, in order.
    FSumOrd,
    /// Leaves the vector version (the chunk is rerun in scalar code) if any lane of `a` is on.
    Bail,
    /// Lanes a[b], a[b+1], ... or a[each lane of b], at + imm bytes, under mask c; zero elsewhere.
    /// `u8` is the scale, `bool`: elements are one byte wide (`VGather` then gives 8 bytes each).
    VLoad(Mem, u8, bool),
    VGather(Mem, u8, bool),
    /// pool: base, first index, value, mask.
    VStore(Mem, u8, bool),
}

#[derive(Clone, Copy, Debug)]
pub struct Inst {
    pub op: Op,
    pub cl: Cl,
    pub a: V,
    pub b: V,
    pub c: V,
    pub imm: i64,
}

#[derive(Clone, Debug)]
pub enum Term {
    None,
    Jmp(B, Vec<V>),
    /// Neither target takes parameters.
    Br(V, B, B),
    Ret(Vec<V>),
    /// Unconditional stop.
    Trap(i64),
}

#[derive(Clone, Debug)]
pub struct Block {
    pub params: Vec<V>,
    pub insts: Vec<V>,
    pub term: Term,
    /// Loop nesting depth.
    pub depth: u32,
}

#[derive(Clone, Debug)]
pub struct LoopInfo {
    pub pre: B,
    pub header: B,
}

#[derive(Clone, Debug, Default)]
pub struct Func {
    pub name: String,
    pub insts: Vec<Inst>,
    pub blocks: Vec<Block>,
    /// Emission order; loops are contiguous.
    pub order: Vec<B>,
    pub pool: Vec<V>,
    pub loops: Vec<LoopInfo>,
    pub ret: Vec<Cl>,
    /// Bytes of scratch area in the frame.
    pub frame: usize,
    /// Uses vector registers.
    pub vector: bool,
}

impl Op {
    /// No effect and no trap: may be removed, shared and moved.
    pub fn pure(self) -> bool {
        use Op::*;
        matches!(self, ConstI | ConstF | Add | Sub | Mul | And | Or | Xor | Shl | Sar | Shr | Neg | MulHi | ICmp(_) | FCmp(_) | FAdd | FSub | FMul | FDiv | FSqrt | FMin | FMax | FAbs | FNeg | FRound(_)
            | I2F | BitsF | BitsI | Frame | Select | Splat | Iota | VICmp(_) | VFCmp(_) | MAnd | MOr | MXor | MAndNot | MNot | MOf | MAny | VSign | Blend | AddM | OrM | Tern | IMax | IMin | VRed(_) | FSumOrd)
    }
    /// Pure except that it may stop the program.
    pub fn traps(self) -> bool {
        use Op::*;
        matches!(self, AddT | SubT | MulT | NegT | Div | Rem | Bounds | F2I)
    }
}

impl Func {
    pub fn block(&mut self, depth: u32) -> B {
        self.blocks.push(Block { params: vec![], insts: vec![], term: Term::None, depth });
        self.blocks.len() as B - 1
    }
    pub fn param(&mut self, b: B, cl: Cl) -> V {
        self.insts.push(Inst { op: Op::Param, cl, a: NONE, b: NONE, c: NONE, imm: b as i64 });
        let v = self.insts.len() as V - 1;
        self.blocks[b as usize].params.push(v);
        v
    }
    pub fn pool_args(&self, i: &Inst) -> &[V] {
        match i.op {
            Op::CallRt(_) | Op::Call | Op::VStore(..) => &self.pool[i.a as usize..(i.a + i.b) as usize],
            _ => &[],
        }
    }
    pub fn args(&self, v: V, mut f: impl FnMut(V)) {
        let i = &self.insts[v as usize];
        match i.op {
            Op::CallRt(_) | Op::Call | Op::VStore(..) => self.pool_args(i).iter().for_each(|&x| f(x)),
            _ => {
                for x in [i.a, i.b, i.c] {
                    if x != NONE {
                        f(x)
                    }
                }
            }
        }
    }
    pub fn succs(&self, b: B, mut f: impl FnMut(B)) {
        match &self.blocks[b as usize].term {
            Term::Jmp(t, _) => f(*t),
            Term::Br(_, a, b) => {
                f(*a);
                f(*b)
            }
            _ => {}
        }
    }

    pub fn dump(&self) -> String {
        let mut o = format!("fn {} frame {}\n", self.name, self.frame);
        for &b in &self.order {
            let bl = &self.blocks[b as usize];
            o += &format!("b{}({}): depth {}\n", b, bl.params.iter().map(|p| format!("v{}:{:?}", p, self.insts[*p as usize].cl)).collect::<Vec<_>>().join(", "), bl.depth);
            for &v in &bl.insts {
                let i = &self.insts[v as usize];
                let mut a = vec![];
                self.args(v, |x| a.push(format!("v{}", x)));
                o += &format!("  v{} = {:?} {} #{}\n", v, i.op, a.join(" "), if i.op == Op::ConstF { f64::from_bits(i.imm as u64).to_string() } else { i.imm.to_string() });
            }
            o += &format!("  {:?}\n", bl.term);
        }
        o
    }
}
