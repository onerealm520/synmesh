#[derive(Clone, Debug)]
pub struct Program {
    pub stmts: Vec<Stmt>,
}

#[derive(Clone, Debug)]
pub enum ParamConstraint {
    Range {
        min: f64,
        max: f64,
        step: Option<f64>,
    },
    Choices(Vec<String>),
}

#[derive(Clone, Debug)]
pub enum Stmt {
    Param {
        name: String,
        default: Expr,
        constraint: Option<ParamConstraint>,
        label: Option<String>,
        unit: Option<String>,
        line: usize,
    },
    Let {
        name: String,
        expr: Expr,
        line: usize,
    },
    Part {
        name: String,
        expr: Expr,
        line: usize,
    },
    Assign {
        name: String,
        expr: Expr,
        line: usize,
    },
    Metric {
        name: String,
        expr: Expr,
        line: usize,
    },
    Assert {
        cond: Expr,
        message: Option<String>,
        line: usize,
    },
    Def {
        name: String,
        params: Vec<(String, Option<Expr>)>,
        body: Expr,
        line: usize,
    },
    ExprStmt {
        expr: Expr,
        line: usize,
    },
}

#[derive(Clone, Debug)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

#[derive(Clone, Debug)]
pub struct CallArg {
    pub name: Option<String>,
    pub value: Expr,
}

#[derive(Clone, Debug)]
pub enum Expr {
    Number(f64),
    Str(String),
    Bool(bool),
    Ident(String),
    List(Vec<Expr>),
    ListComp {
        expr: Box<Expr>,
        var: String,
        iter: Box<Expr>,
    },
    Tuple(Vec<Expr>),
    UnaryNeg(Box<Expr>),
    UnaryNot(Box<Expr>),
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    Call {
        name: String,
        args: Vec<CallArg>,
        line: usize,
    },
    Pipe {
        lhs: Box<Expr>,
        func: String,
        args: Vec<CallArg>,
        line: usize,
    },
    If {
        cond: Box<Expr>,
        then_br: Box<Expr>,
        else_br: Box<Expr>,
    },
}
