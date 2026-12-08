use crate::ast::{BinOp, CallArg, Expr, ParamConstraint, Program, Stmt};
use crate::lexer::{Token, TokenKind};

pub struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    pub fn new(tokens: Vec<Token>) -> Self {
        Self { tokens, pos: 0 }
    }

    fn peek(&self) -> &Token {
        &self.tokens[self.pos.min(self.tokens.len() - 1)]
    }

    fn peek_next(&self) -> Option<&Token> {
        self.tokens.get(self.pos + 1)
    }

    fn advance(&mut self) -> Token {
        let tok = self.peek().clone();
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        tok
    }

    fn skip_seps(&mut self) {
        while matches!(self.peek().kind, TokenKind::Newline | TokenKind::Semicolon) {
            self.advance();
        }
    }

    fn skip_newlines(&mut self) {
        while matches!(self.peek().kind, TokenKind::Newline) {
            self.advance();
        }
    }

    fn expect(&mut self, expected: &TokenKind) -> Result<Token, String> {
        let tok = self.peek().clone();
        if &tok.kind == expected {
            Ok(self.advance())
        } else {
            Err(format!(
                "line {}: expected {:?}, found {:?}",
                tok.line, expected, tok.kind
            ))
        }
    }

    fn expect_ident(&mut self) -> Result<(String, usize), String> {
        let tok = self.advance();
        match tok.kind {
            TokenKind::Ident(s) => Ok((s, tok.line)),
            other => Err(format!(
                "line {}: expected identifier, found {:?}",
                tok.line, other
            )),
        }
    }

    pub fn parse_program(&mut self) -> Result<Program, String> {
        let mut stmts = Vec::new();
        self.skip_seps();
        while !matches!(self.peek().kind, TokenKind::Eof) {
            stmts.push(self.parse_stmt()?);
            self.skip_seps();
        }
        Ok(Program { stmts })
    }

    fn parse_stmt(&mut self) -> Result<Stmt, String> {
        let line = self.peek().line;
        match &self.peek().kind {
            TokenKind::Param => {
                self.advance();
                let (name, _) = self.expect_ident()?;
                self.expect(&TokenKind::Eq)?;
                let default = self.parse_expr()?;
                let mut constraint = None;
                if matches!(self.peek().kind, TokenKind::LBracket) {
                    constraint = Some(self.parse_param_constraint()?);
                }
                let mut label = None;
                let mut unit = None;
                if let TokenKind::Str(s) = &self.peek().kind {
                    label = Some(s.clone());
                    self.advance();
                }
                if let TokenKind::Str(s) = &self.peek().kind {
                    unit = Some(s.clone());
                    self.advance();
                }
                Ok(Stmt::Param {
                    name,
                    default,
                    constraint,
                    label,
                    unit,
                    line,
                })
            }
            TokenKind::Let => {
                self.advance();
                let (name, _) = self.expect_ident()?;
                self.expect(&TokenKind::Eq)?;
                let expr = self.parse_expr()?;
                Ok(Stmt::Let { name, expr, line })
            }
            TokenKind::Part => {
                self.advance();
                let (name, _) = self.expect_ident()?;
                self.expect(&TokenKind::Eq)?;
                let expr = self.parse_expr()?;
                Ok(Stmt::Part { name, expr, line })
            }
            TokenKind::Metric => {
                self.advance();
                let (name, _) = self.expect_ident()?;
                self.expect(&TokenKind::Eq)?;
                let expr = self.parse_expr()?;
                Ok(Stmt::Metric { name, expr, line })
            }
            TokenKind::Assert => {
                self.advance();
                let cond = self.parse_expr()?;
                let message = if let TokenKind::Str(s) = &self.peek().kind {
                    let msg = s.clone();
                    self.advance();
                    Some(msg)
                } else {
                    None
                };
                Ok(Stmt::Assert {
                    cond,
                    message,
                    line,
                })
            }
            TokenKind::Def => {
                self.advance();
                let (name, _) = self.expect_ident()?;
                self.expect(&TokenKind::LParen)?;
                self.skip_newlines();
                let mut params = Vec::new();
                if !matches!(self.peek().kind, TokenKind::RParen) {
                    loop {
                        self.skip_newlines();
                        if matches!(self.peek().kind, TokenKind::RParen) {
                            break;
                        }
                        let (pname, _) = self.expect_ident()?;
                        let default = if matches!(self.peek().kind, TokenKind::Eq) {
                            self.advance();
                            Some(self.parse_expr()?)
                        } else {
                            None
                        };
                        params.push((pname, default));
                        self.skip_newlines();
                        if matches!(self.peek().kind, TokenKind::Comma) {
                            self.advance();
                        } else {
                            break;
                        }
                    }
                }
                self.expect(&TokenKind::RParen)?;
                self.expect(&TokenKind::Eq)?;
                let body = self.parse_expr()?;
                Ok(Stmt::Def {
                    name,
                    params,
                    body,
                    line,
                })
            }
            TokenKind::Ident(_)
                if matches!(self.peek_next().map(|t| &t.kind), Some(TokenKind::Eq)) =>
            {
                let (name, _) = self.expect_ident()?;
                self.expect(&TokenKind::Eq)?;
                let expr = self.parse_expr()?;
                Ok(Stmt::Assign { name, expr, line })
            }
            _ => {
                let expr = self.parse_expr()?;
                Ok(Stmt::ExprStmt { expr, line })
            }
        }
    }

    fn parse_param_constraint(&mut self) -> Result<ParamConstraint, String> {
        self.expect(&TokenKind::LBracket)?;
        self.skip_newlines();
        // Either `[min..max]` / `[min..max step s]` OR `["a", "b", "c"]`
        if let TokenKind::Str(_) = self.peek().kind {
            let mut choices = Vec::new();
            loop {
                self.skip_newlines();
                match self.advance().kind {
                    TokenKind::Str(s) => choices.push(s),
                    other => {
                        return Err(format!(
                            "line {}: expected string choice in param enum, found {:?}",
                            self.peek().line,
                            other
                        ))
                    }
                }
                self.skip_newlines();
                if matches!(self.peek().kind, TokenKind::Comma) {
                    self.advance();
                    self.skip_newlines();
                    if matches!(self.peek().kind, TokenKind::RBracket) {
                        break;
                    }
                } else {
                    break;
                }
            }
            self.expect(&TokenKind::RBracket)?;
            Ok(ParamConstraint::Choices(choices))
        } else {
            let min = self.parse_signed_number()?;
            self.expect(&TokenKind::DotDot)?;
            let max = self.parse_signed_number()?;
            let mut step = None;
            if matches!(self.peek().kind, TokenKind::Step) {
                self.advance();
                step = Some(self.parse_signed_number()?);
            }
            self.skip_newlines();
            self.expect(&TokenKind::RBracket)?;
            Ok(ParamConstraint::Range { min, max, step })
        }
    }

    fn parse_signed_number(&mut self) -> Result<f64, String> {
        let neg = if matches!(self.peek().kind, TokenKind::Minus) {
            self.advance();
            true
        } else {
            false
        };
        let tok = self.advance();
        match tok.kind {
            TokenKind::Number(v) => Ok(if neg { -v } else { v }),
            other => Err(format!(
                "line {}: expected number, found {:?}",
                tok.line, other
            )),
        }
    }

    fn parse_expr(&mut self) -> Result<Expr, String> {
        if matches!(self.peek().kind, TokenKind::If) {
            self.advance();
            let cond = self.parse_or()?;
            self.skip_newlines();
            self.expect(&TokenKind::Then)?;
            self.skip_newlines();
            let then_br = self.parse_expr()?;
            self.skip_newlines();
            self.expect(&TokenKind::Else)?;
            self.skip_newlines();
            let else_br = self.parse_expr()?;
            return Ok(Expr::If {
                cond: Box::new(cond),
                then_br: Box::new(then_br),
                else_br: Box::new(else_br),
            });
        }
        self.parse_pipe()
    }

    fn parse_pipe(&mut self) -> Result<Expr, String> {
        let mut expr = self.parse_or()?;
        loop {
            // Allow multi-line pipe chains: `box(...) \n | cut(...) \n | mat(...)`
            let saved = self.pos;
            self.skip_newlines();
            if matches!(self.peek().kind, TokenKind::Pipe) {
                self.advance();
                self.skip_newlines();
                let (func, line) = self.expect_ident()?;
                let args = if matches!(self.peek().kind, TokenKind::LParen) {
                    self.parse_call_args()?
                } else {
                    Vec::new()
                };
                expr = Expr::Pipe {
                    lhs: Box::new(expr),
                    func,
                    args,
                    line,
                };
            } else {
                self.pos = saved;
                break;
            }
        }
        Ok(expr)
    }

    fn parse_or(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_and()?;
        while matches!(self.peek().kind, TokenKind::Or) {
            self.advance();
            let rhs = self.parse_and()?;
            lhs = Expr::Binary {
                op: BinOp::Or,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_and(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_not()?;
        while matches!(self.peek().kind, TokenKind::And) {
            self.advance();
            let rhs = self.parse_not()?;
            lhs = Expr::Binary {
                op: BinOp::And,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_not(&mut self) -> Result<Expr, String> {
        if matches!(self.peek().kind, TokenKind::Not) {
            self.advance();
            let inner = self.parse_not()?;
            return Ok(Expr::UnaryNot(Box::new(inner)));
        }
        self.parse_comparison()
    }

    fn parse_comparison(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_additive()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::EqEq => BinOp::Eq,
                TokenKind::BangEq => BinOp::Ne,
                TokenKind::Lt => BinOp::Lt,
                TokenKind::LtEq => BinOp::Le,
                TokenKind::Gt => BinOp::Gt,
                TokenKind::GtEq => BinOp::Ge,
                _ => break,
            };
            self.advance();
            let rhs = self.parse_additive()?;
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_additive(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_multiplicative()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::Plus => BinOp::Add,
                TokenKind::Minus => BinOp::Sub,
                _ => break,
            };
            self.advance();
            let rhs = self.parse_multiplicative()?;
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_multiplicative(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_unary()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::Star => BinOp::Mul,
                TokenKind::Slash => BinOp::Div,
                _ => break,
            };
            self.advance();
            let rhs = self.parse_unary()?;
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self) -> Result<Expr, String> {
        if matches!(self.peek().kind, TokenKind::Minus) {
            self.advance();
            let inner = self.parse_unary()?;
            return Ok(Expr::UnaryNeg(Box::new(inner)));
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Result<Expr, String> {
        let tok = self.peek().clone();
        match tok.kind {
            TokenKind::Number(v) => {
                self.advance();
                Ok(Expr::Number(v))
            }
            TokenKind::Str(s) => {
                self.advance();
                Ok(Expr::Str(s))
            }
            TokenKind::True => {
                self.advance();
                Ok(Expr::Bool(true))
            }
            TokenKind::False => {
                self.advance();
                Ok(Expr::Bool(false))
            }
            TokenKind::Ident(name) => {
                let line = tok.line;
                self.advance();
                if matches!(self.peek().kind, TokenKind::LParen) {
                    let args = self.parse_call_args()?;
                    Ok(Expr::Call { name, args, line })
                } else {
                    Ok(Expr::Ident(name))
                }
            }
            TokenKind::LParen => {
                self.advance();
                self.skip_newlines();
                let first = self.parse_expr()?;
                self.skip_newlines();
                if matches!(self.peek().kind, TokenKind::Comma) {
                    let mut elems = vec![first];
                    while matches!(self.peek().kind, TokenKind::Comma) {
                        self.advance();
                        self.skip_newlines();
                        if matches!(self.peek().kind, TokenKind::RParen) {
                            break;
                        }
                        elems.push(self.parse_expr()?);
                        self.skip_newlines();
                    }
                    self.expect(&TokenKind::RParen)?;
                    Ok(Expr::Tuple(elems))
                } else {
                    self.expect(&TokenKind::RParen)?;
                    Ok(first)
                }
            }
            TokenKind::LBracket => {
                self.advance();
                self.skip_newlines();
                if matches!(self.peek().kind, TokenKind::RBracket) {
                    self.advance();
                    return Ok(Expr::List(Vec::new()));
                }
                let first = self.parse_expr()?;
                self.skip_newlines();
                if matches!(self.peek().kind, TokenKind::For) {
                    self.advance();
                    let (var, _) = self.expect_ident()?;
                    self.expect(&TokenKind::In)?;
                    let iter = self.parse_expr()?;
                    self.skip_newlines();
                    self.expect(&TokenKind::RBracket)?;
                    return Ok(Expr::ListComp {
                        expr: Box::new(first),
                        var,
                        iter: Box::new(iter),
                    });
                }
                let mut elems = vec![first];
                while matches!(self.peek().kind, TokenKind::Comma) {
                    self.advance();
                    self.skip_newlines();
                    if matches!(self.peek().kind, TokenKind::RBracket) {
                        break;
                    }
                    elems.push(self.parse_expr()?);
                    self.skip_newlines();
                }
                self.expect(&TokenKind::RBracket)?;
                Ok(Expr::List(elems))
            }
            other => Err(format!(
                "line {}: unexpected token {:?} in expression",
                tok.line, other
            )),
        }
    }

    fn parse_call_args(&mut self) -> Result<Vec<CallArg>, String> {
        self.expect(&TokenKind::LParen)?;
        self.skip_newlines();
        let mut args = Vec::new();
        if !matches!(self.peek().kind, TokenKind::RParen) {
            loop {
                self.skip_newlines();
                if matches!(self.peek().kind, TokenKind::RParen) {
                    break;
                }
                if let TokenKind::Ident(_) = &self.peek().kind {
                    if matches!(self.peek_next().map(|t| &t.kind), Some(TokenKind::Eq)) {
                        let (k, _) = self.expect_ident()?;
                        self.expect(&TokenKind::Eq)?;
                        let v = self.parse_expr()?;
                        args.push(CallArg {
                            name: Some(k),
                            value: v,
                        });
                    } else {
                        let v = self.parse_expr()?;
                        args.push(CallArg {
                            name: None,
                            value: v,
                        });
                    }
                } else {
                    let v = self.parse_expr()?;
                    args.push(CallArg {
                        name: None,
                        value: v,
                    });
                }
                self.skip_newlines();
                if matches!(self.peek().kind, TokenKind::Comma) {
                    self.advance();
                } else {
                    break;
                }
            }
        }
        self.expect(&TokenKind::RParen)?;
        Ok(args)
    }
}
