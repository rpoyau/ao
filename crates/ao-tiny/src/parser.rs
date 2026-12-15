//! Functionless declarative parser for native a|Omega 2.0 `.ao` fixtures.
//!
//! Rejects `id(args)` function calls, implicit `main`, positional indexing `xs[0]`,
//! and `Null` coerced into hinge/carrier positions at parse time.

use afc_core::{
    BoundaryRole, CarrierAtom, ClosedWindow, HalfOpenWindow, LocalContrast, Q4Axis,
};

use crate::ast::{
    AdmTarget, AdmitPrefixDecl, ArenaWriteDecl, BareMetalProbeDecl, BoundaryDecl, BoundaryEntry,
    BypassDecl, CarrierDecl, CarrierFromCountsDecl, CausalDecl, CtlDecl, CurlLoopDecl, DocBlock,
    ElasticMemDecl, FieldValue, FrgLinkDecl, FusedCutDecl, HwJitDecl, InjectDecl, LiveHwLoopDecl,
    MountDecl, MulticoreMeshDecl, NamedField, ObserveDecl, OctaveCloseDecl, OwnerDecl, PermitDecl,
    Program, QueryDecl, QueryKind, RebalanceDecl, ResonateArm, ResonateDecl, RespoolDecl,
    RetainRefDecl, ScopeDecl, SettleDecl, Stmt, StoreBeatDecl, T3bInsertDecl, TargetDecl,
    UnspoolDecl, WalkDecl, WalkStep, WindowDecl, WindowKind,
};
use crate::error::{AoError, ErrorCode, Span};
use crate::lexer::{lex, Token, TokenKind};

pub fn parse_str(src: &str) -> Result<Program, AoError> {
    let tokens = lex(src)?;
    parse_tokens(&tokens)
}

pub fn parse_tokens(tokens: &[Token]) -> Result<Program, AoError> {
    let mut p = Parser { tokens, pos: 0 };
    p.parse_program()
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> &'a Token {
        &self.tokens[self.pos.min(self.tokens.len() - 1)]
    }

    fn peek_n(&self, offset: usize) -> &'a Token {
        &self.tokens[(self.pos + offset).min(self.tokens.len() - 1)]
    }

    fn advance(&mut self) -> &'a Token {
        let tok = self.peek();
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        tok
    }

    fn expect(&mut self, expected: &TokenKind) -> Result<&'a Token, AoError> {
        let tok = self.peek();
        if &tok.kind == expected {
            Ok(self.advance())
        } else {
            Err(AoError::new(
                "parse",
                ErrorCode::UnexpectedToken,
                tok.span,
                format!("expected {:?}, found {:?}", expected, tok.kind),
            ))
        }
    }

    fn expect_ident(&mut self) -> Result<(String, Span), AoError> {
        let tok = self.peek();
        match &tok.kind {
            TokenKind::Ident(name) => {
                let s = name.clone();
                let sp = tok.span;
                self.advance();
                Ok((s, sp))
            }
            _ => Err(AoError::new(
                "parse",
                ErrorCode::UnexpectedToken,
                tok.span,
                format!("expected identifier, found {:?}", tok.kind),
            )),
        }
    }

    fn expect_int(&mut self) -> Result<(i64, Span), AoError> {
        let tok = self.peek();
        match tok.kind {
            TokenKind::Int(v) => {
                let sp = tok.span;
                self.advance();
                Ok((v, sp))
            }
            _ => Err(AoError::new(
                "parse",
                ErrorCode::UnexpectedToken,
                tok.span,
                format!("expected integer literal, found {:?}", tok.kind),
            )),
        }
    }

    fn parse_program(&mut self) -> Result<Program, AoError> {
        let mut docs = Vec::new();
        let mut scopes = Vec::new();
        while !matches!(self.peek().kind, TokenKind::Eof) {
            match &self.peek().kind {
                TokenKind::Doc(text) => {
                    docs.push(DocBlock {
                        span: self.peek().span,
                        text: text.clone(),
                    });
                    self.advance();
                }
                TokenKind::Ident(kw) if kw == "scope" => {
                    scopes.push(self.parse_scope()?);
                }
                TokenKind::Ident(name) => {
                    // Check for forbidden implicit `main` or top-level function call `id(...)`
                    let sp = self.peek().span;
                    if name == "main" {
                        return Err(AoError::new(
                            "parse",
                            ErrorCode::ImplicitMainForbidden,
                            sp,
                            "implicit callable 'main' entry is forbidden (D1/G3)",
                        ));
                    }
                    if matches!(self.peek_n(1).kind, TokenKind::LParen) {
                        return Err(AoError::new(
                            "parse",
                            ErrorCode::FunctionCallForbidden,
                            sp,
                            format!("function call '{}(...)' is forbidden (D1/G3)", name),
                        ));
                    }
                    if matches!(self.peek_n(1).kind, TokenKind::LBracket) {
                        return Err(AoError::new(
                            "parse",
                            ErrorCode::IndexForbiddenC04,
                            sp,
                            format!("positional indexing '{}[...]' is forbidden (C04=204)", name),
                        ));
                    }
                    return Err(AoError::new(
                        "parse",
                        ErrorCode::UnexpectedToken,
                        sp,
                        format!("unexpected top-level identifier '{}'; expected 'scope'", name),
                    ));
                }
                _ => {
                    let tok = self.peek();
                    return Err(AoError::new(
                        "parse",
                        ErrorCode::UnexpectedToken,
                        tok.span,
                        format!("unexpected top-level token {:?}", tok.kind),
                    ));
                }
            }
        }
        Ok(Program { docs, scopes })
    }

    fn parse_scope(&mut self) -> Result<ScopeDecl, AoError> {
        let sp = self.advance().span; // consume "scope"
        let (name, name_sp) = self.expect_ident()?;
        if name == "main" && matches!(self.peek().kind, TokenKind::LParen) {
            return Err(AoError::new(
                "parse",
                ErrorCode::ImplicitMainForbidden,
                name_sp,
                "callable 'main' entry is forbidden (D1/G3)",
            ));
        }
        self.expect(&TokenKind::Colon)?;
        let (anchor_name, _) = self.expect_ident()?;
        self.expect(&TokenKind::Turnstile)?;
        self.expect(&TokenKind::LParen)?;

        let mut role = BoundaryRole::SelfRole;
        let mut stmts = Vec::new();
        while !matches!(self.peek().kind, TokenKind::RParen | TokenKind::Eof) {
            match &self.peek().kind {
                TokenKind::Doc(_) => {
                    self.advance();
                }
                TokenKind::Query => {
                    stmts.push(Stmt::Query(self.parse_query(QueryKind::Query)?));
                }
                TokenKind::Audit => {
                    stmts.push(Stmt::Query(self.parse_query(QueryKind::Audit)?));
                }
                TokenKind::Ident(kw) => {
                    let kw_str = kw.as_str();
                    let kw_sp = self.peek().span;
                    // Reject any generic call `id(...)` or subscript `id[...]`
                    if kw_str == "main" && matches!(self.peek_n(1).kind, TokenKind::LParen) {
                        return Err(AoError::new(
                            "parse",
                            ErrorCode::ImplicitMainForbidden,
                            kw_sp,
                            "callable 'main()' is forbidden (D1/G3)",
                        ));
                    }
                    if !matches!(kw_str, "adm" | "w") && matches!(self.peek_n(1).kind, TokenKind::LParen)
                    {
                        return Err(AoError::new(
                            "parse",
                            ErrorCode::FunctionCallForbidden,
                            kw_sp,
                            format!("function call '{}(...)' is forbidden in functionless a|Omega 2.0 (D1/G3)", kw_str),
                        ));
                    }
                    if matches!(self.peek_n(1).kind, TokenKind::LBracket) {
                        return Err(AoError::new(
                            "parse",
                            ErrorCode::IndexForbiddenC04,
                            kw_sp,
                            format!("positional indexing '{}[...]' is forbidden (C04=204)", kw_str),
                        ));
                    }
                    match kw_str {
                        "role" => {
                            self.advance();
                            self.expect(&TokenKind::Eq)?;
                            role = self.parse_role()?;
                            self.expect(&TokenKind::Semi)?;
                        }
                        "owner" => stmts.push(Stmt::Owner(self.parse_owner()?)),
                        "boundary" => stmts.push(Stmt::Boundary(self.parse_boundary()?)),
                        "carrier" => stmts.push(Stmt::Carrier(self.parse_carrier()?)),
                        "walk" => stmts.push(Stmt::Walk(self.parse_walk()?)),
                        "contact" => stmts.push(Stmt::Window(self.parse_window_decl(true)?)),
                        "returns" => stmts.push(Stmt::Window(self.parse_window_decl(false)?)),
                        "causal" => stmts.push(Stmt::Causal(self.parse_causal()?)),
                        "admit_prefix" => stmts.push(Stmt::AdmitPrefix(self.parse_admit_prefix()?)),
                        "between" => stmts.push(Stmt::FrgLink(self.parse_frg_link()?)),
                        "permit" => stmts.push(Stmt::Permit(self.parse_permit()?)),
                        "settle" => stmts.push(Stmt::Settle(self.parse_settle()?)),
                        "observe" => stmts.push(Stmt::Observe(self.parse_observe()?)),
                        "resonate" => stmts.push(Stmt::Resonate(self.parse_resonate()?)),
                        "mount" => stmts.push(Stmt::Mount(self.parse_mount(false)?)),
                        "bind" => stmts.push(Stmt::Mount(self.parse_mount(true)?)),
                        "ctl" => stmts.push(Stmt::Ctl(self.parse_ctl()?)),
                        "inject" => stmts.push(Stmt::Inject(self.parse_inject()?)),
                        "rebalance" => stmts.push(Stmt::Rebalance(self.parse_rebalance()?)),
                        "curl" => stmts.push(Stmt::CurlLoop(self.parse_curl_loop()?)),
                        "unspool" => stmts.push(Stmt::Unspool(self.parse_unspool()?)),
                        "respool" => stmts.push(Stmt::Respool(self.parse_respool()?)),
                        "retain_ref" => stmts.push(Stmt::RetainRef(self.parse_retain_ref()?)),
                        "arena_write" => stmts.push(Stmt::ArenaWrite(self.parse_arena_write()?)),
                        "bypass_outer" => stmts.push(Stmt::Bypass(self.parse_bypass()?)),
                        "target" => stmts.push(Stmt::Target(self.parse_target()?)),
                        "t3b_insert" => stmts.push(Stmt::T3bInsert(self.parse_t3b_insert()?)),
                        "octave_close" => stmts.push(Stmt::OctaveClose(self.parse_octave_close()?)),
                        "carrier_from_counts" => {
                            stmts.push(Stmt::CarrierFromCounts(self.parse_carrier_from_counts()?))
                        }
                        "hw_jit" => stmts.push(Stmt::HwJit(self.parse_hw_jit()?)),
                        "fused_cut" => stmts.push(Stmt::FusedCut(self.parse_fused_cut()?)),
                        "live_hw_loop" => stmts.push(Stmt::LiveHwLoop(self.parse_live_hw_loop()?)),
                        "bare_metal_probe" => {
                            stmts.push(Stmt::BareMetalProbe(self.parse_bare_metal_probe()?))
                        }
                        "multicore_mesh" => {
                            stmts.push(Stmt::MulticoreMesh(self.parse_multicore_mesh()?))
                        }
                        "elastic_mem" => stmts.push(Stmt::ElasticMem(self.parse_elastic_mem()?)),
                        "store_beat" => stmts.push(Stmt::StoreBeat(self.parse_store_beat()?)),
                        "hinge" => {
                            // Catch explicit hostile `hinge = null;`
                            self.advance();
                            self.expect(&TokenKind::Eq)?;
                            if matches!(self.peek().kind, TokenKind::Null) {
                                return Err(AoError::new(
                                    "parse",
                                    ErrorCode::NullToHingeCoercion,
                                    self.peek().span,
                                    "cannot coerce Null to structural hinge 0_H",
                                ));
                            }
                            self.expect(&TokenKind::ZeroH)?;
                            self.expect(&TokenKind::Semi)?;
                        }
                        _ => {
                            return Err(AoError::new(
                                "parse",
                                ErrorCode::UnexpectedToken,
                                kw_sp,
                                format!("unexpected statement keyword '{}'", kw_str),
                            ));
                        }
                    }
                }
                _ => {
                    let tok = self.peek();
                    return Err(AoError::new(
                        "parse",
                        ErrorCode::UnexpectedToken,
                        tok.span,
                        format!("unexpected token {:?} inside scope", tok.kind),
                    ));
                }
            }
        }
        self.expect(&TokenKind::RParen)?;
        Ok(ScopeDecl {
            name,
            anchor_name,
            role,
            stmts,
            span: sp,
        })
    }

    fn parse_role(&mut self) -> Result<BoundaryRole, AoError> {
        let tok = self.advance();
        match tok.kind {
            TokenKind::Null => Ok(BoundaryRole::NullRole),
            TokenKind::SelfKw => Ok(BoundaryRole::SelfRole),
            TokenKind::BetweenKw => Ok(BoundaryRole::BetweenH1),
            TokenKind::NotSelfKw => Ok(BoundaryRole::NotSelf),
            _ => Err(AoError::new(
                "parse",
                ErrorCode::UnexpectedToken,
                tok.span,
                format!("expected SELF / BETWEEN / NOT-SELF / Null, found {:?}", tok.kind),
            )),
        }
    }

    fn parse_boundary(&mut self) -> Result<BoundaryDecl, AoError> {
        let sp = self.advance().span; // "boundary"
        let (name, _) = self.expect_ident()?;
        self.expect(&TokenKind::Colon)?;
        self.expect(&TokenKind::LBrace)?;
        let mut entries = Vec::new();
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            let (kw, entry_sp) = self.expect_ident()?;
            let is_weight = match kw.as_str() {
                "adm" => false,
                "w" => true,
                _ => {
                    return Err(AoError::new(
                        "parse",
                        ErrorCode::UnexpectedToken,
                        entry_sp,
                        format!("expected 'adm' or 'w' in boundary block, found '{}'", kw),
                    ));
                }
            };
            self.expect(&TokenKind::LParen)?;
            let target = self.parse_adm_target()?;
            self.expect(&TokenKind::Semi)?;
            let (b_name, _) = self.expect_ident()?;
            self.expect(&TokenKind::RParen)?;
            self.expect(&TokenKind::Eq)?;
            let (value, _) = self.expect_int()?;
            self.expect(&TokenKind::Semi)?;
            entries.push(BoundaryEntry {
                is_weight,
                target,
                boundary_name: b_name,
                value,
                span: entry_sp,
            });
        }
        self.expect(&TokenKind::RBrace)?;
        self.expect(&TokenKind::Semi)?;
        Ok(BoundaryDecl {
            name,
            entries,
            span: sp,
        })
    }

    fn parse_adm_target(&mut self) -> Result<AdmTarget, AoError> {
        let tok = self.peek();
        match &tok.kind {
            TokenKind::ZeroH => {
                self.advance();
                Ok(AdmTarget::Hinge)
            }
            TokenKind::ZeroD => {
                self.advance();
                Ok(AdmTarget::Dwell)
            }
            TokenKind::PosEps => {
                self.advance();
                Ok(AdmTarget::PosEps)
            }
            TokenKind::NegEps => {
                self.advance();
                Ok(AdmTarget::NegEps)
            }
            TokenKind::Null => Err(AoError::new(
                "parse",
                ErrorCode::NullToHingeCoercion,
                tok.span,
                "Null cannot be used as an admissible boundary fibre/hinge target",
            )),
            TokenKind::Ident(name) => {
                let s = name.clone();
                let sp = tok.span;
                self.advance();
                if matches!(self.peek().kind, TokenKind::BiArrow) {
                    self.advance();
                    let (rhs, _) = self.expect_ident()?;
                    return Ok(AdmTarget::Link(s, rhs));
                }
                match s.as_str() {
                    "e1" => Ok(AdmTarget::Axis(Q4Axis::E1)),
                    "e2" => Ok(AdmTarget::Axis(Q4Axis::E2)),
                    "e3" => Ok(AdmTarget::Axis(Q4Axis::E3)),
                    "e4" => Ok(AdmTarget::Axis(Q4Axis::E4)),
                    _ => Err(AoError::new(
                        "parse",
                        ErrorCode::UnexpectedToken,
                        sp,
                        format!("unknown admissibility target '{}'", s),
                    )),
                }
            }
            _ => Err(AoError::new(
                "parse",
                ErrorCode::UnexpectedToken,
                tok.span,
                format!("unexpected admissibility target {:?}", tok.kind),
            )),
        }
    }

    fn parse_carrier_frame(&mut self) -> Result<Vec<CarrierAtom>, AoError> {
        self.expect(&TokenKind::LBracket)?;
        let mut atoms = Vec::new();
        while !matches!(self.peek().kind, TokenKind::RBracket | TokenKind::Eof) {
            match self.peek().kind {
                TokenKind::Pipe => {
                    self.advance();
                }
                TokenKind::PosEps => {
                    self.advance();
                    atoms.push(CarrierAtom::POS);
                }
                TokenKind::NegEps => {
                    self.advance();
                    atoms.push(CarrierAtom::NEG);
                }
                TokenKind::Int(1) => {
                    self.advance();
                    atoms.push(CarrierAtom::POS);
                }
                TokenKind::Int(-1) => {
                    self.advance();
                    atoms.push(CarrierAtom::NEG);
                }
                TokenKind::ZeroH => {
                    self.advance();
                    atoms.push(CarrierAtom::HINGE);
                }
                TokenKind::ZeroD => {
                    self.advance();
                    atoms.push(CarrierAtom::DWELL);
                }
                TokenKind::Null => {
                    return Err(AoError::new(
                        "parse",
                        ErrorCode::NullToHingeCoercion,
                        self.peek().span,
                        "Null cannot be coerced into a hinge-framed carrier atom (0_H / 0_D / +/-eps only)",
                    ));
                }
                _ => {
                    let tok = self.peek();
                    return Err(AoError::new(
                        "parse",
                        ErrorCode::UnexpectedToken,
                        tok.span,
                        format!("unexpected carrier atom {:?}", tok.kind),
                    ));
                }
            }
        }
        self.expect(&TokenKind::RBracket)?;
        Ok(atoms)
    }

    fn parse_carrier(&mut self) -> Result<CarrierDecl, AoError> {
        let sp = self.advance().span; // "carrier"
        let (name, _) = self.expect_ident()?;
        self.expect(&TokenKind::Eq)?;
        let atoms = self.parse_carrier_frame()?;
        self.expect(&TokenKind::Semi)?;
        Ok(CarrierDecl {
            name,
            atoms,
            span: sp,
        })
    }

    fn parse_owner(&mut self) -> Result<OwnerDecl, AoError> {
        let sp = self.advance().span; // "owner"
        let (name, _) = self.expect_ident()?;
        self.expect(&TokenKind::LBrace)?;
        let mut scope_id = 1u32;
        let mut anchor_id = 1u64;
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            let (k, ksp) = self.expect_ident()?;
            self.expect(&TokenKind::Eq)?;
            let (v, _) = self.expect_int()?;
            self.expect(&TokenKind::Semi)?;
            match k.as_str() {
                "scope" => scope_id = v.max(0) as u32,
                "anchor" => anchor_id = v.max(0) as u64,
                _ => {
                    return Err(AoError::new(
                        "parse",
                        ErrorCode::UnexpectedToken,
                        ksp,
                        format!("unknown owner field '{}'", k),
                    ));
                }
            }
        }
        self.expect(&TokenKind::RBrace)?;
        self.expect(&TokenKind::Semi)?;
        Ok(OwnerDecl {
            name,
            scope_id,
            anchor_id,
            span: sp,
        })
    }

    fn parse_walk(&mut self) -> Result<WalkDecl, AoError> {
        let sp = self.advance().span; // "walk"
        let (name, _) = self.expect_ident()?;
        let mut owner = None;
        if let TokenKind::Ident(kw) = &self.peek().kind {
            if kw == "owner" {
                self.advance();
                let (own, _) = self.expect_ident()?;
                owner = Some(own);
            }
        }
        let (on_kw, on_sp) = self.expect_ident()?;
        if on_kw != "on" {
            return Err(AoError::new(
                "parse",
                ErrorCode::UnexpectedToken,
                on_sp,
                "expected 'on' after walk name",
            ));
        }
        let (boundary, _) = self.expect_ident()?;
        let mut lineage_id = 1u32;
        let mut start_cut = 0i64;
        if let TokenKind::Ident(kw) = &self.peek().kind {
            if kw == "lineage" {
                self.advance();
                let (lin, _) = self.expect_int()?;
                lineage_id = lin.max(0) as u32;
            }
        }
        if let TokenKind::Ident(kw) = &self.peek().kind {
            if kw == "from" {
                self.advance();
                let (c, _) = self.expect_int()?;
                start_cut = c;
            }
        }
        self.expect(&TokenKind::Colon)?;
        let mut steps = Vec::new();
        loop {
            steps.push(self.parse_walk_step()?);
            if matches!(self.peek().kind, TokenKind::Squiggle) {
                self.advance();
            } else {
                break;
            }
        }
        self.expect(&TokenKind::Semi)?;
        Ok(WalkDecl {
            name,
            owner,
            boundary,
            lineage_id,
            start_cut,
            steps,
            span: sp,
        })
    }

    fn parse_walk_step(&mut self) -> Result<WalkStep, AoError> {
        let tok = self.peek();
        match tok.kind {
            TokenKind::PosEps | TokenKind::NegEps => {
                let contrast = if matches!(tok.kind, TokenKind::PosEps) {
                    LocalContrast::Pos
                } else {
                    LocalContrast::Neg
                };
                self.advance();
                self.expect(&TokenKind::At)?;
                let (ax_name, ax_sp) = self.expect_ident()?;
                let axis = match ax_name.as_str() {
                    "e1" => Q4Axis::E1,
                    "e2" => Q4Axis::E2,
                    "e3" => Q4Axis::E3,
                    "e4" => Q4Axis::E4,
                    _ => {
                        return Err(AoError::new(
                            "parse",
                            ErrorCode::UnexpectedToken,
                            ax_sp,
                            format!("expected Q4 axis e1..e4, found '{}'", ax_name),
                        ));
                    }
                };
                Ok(WalkStep::Edge { contrast, axis })
            }
            TokenKind::ZeroH => {
                self.advance();
                Ok(WalkStep::Hinge)
            }
            TokenKind::ZeroD => {
                self.advance();
                Ok(WalkStep::Dwell)
            }
            TokenKind::FoldUp => {
                self.advance();
                Ok(WalkStep::FoldUp)
            }
            TokenKind::ExposeDown => {
                self.advance();
                Ok(WalkStep::ExposeDown)
            }
            TokenKind::Null => Err(AoError::new(
                "parse",
                ErrorCode::NullToHingeCoercion,
                tok.span,
                "Null cannot step as a hinge or edge inside a walk",
            )),
            _ => Err(AoError::new(
                "parse",
                ErrorCode::UnexpectedToken,
                tok.span,
                format!("unexpected walk step token {:?}", tok.kind),
            )),
        }
    }

    fn parse_window_lit(&mut self) -> Result<(WindowKind, Span), AoError> {
        let tok = self.peek();
        let sp = tok.span;
        match tok.kind {
            TokenKind::LBracket => {
                self.advance();
                let (u, _) = self.expect_int()?;
                self.expect(&TokenKind::Comma)?;
                let (v, _) = self.expect_int()?;
                self.expect(&TokenKind::RBracket)?;
                let cw = ClosedWindow::new(u, v).ok_or_else(|| {
                    AoError::new(
                        "parse",
                        ErrorCode::SyntaxError,
                        sp,
                        format!("invalid closed window [{}, {}] (requires u <= v)", u, v),
                    )
                })?;
                Ok((WindowKind::Closed(cw), sp))
            }
            TokenKind::LParen => {
                self.advance();
                let (u, _) = self.expect_int()?;
                self.expect(&TokenKind::Comma)?;
                let (v, _) = self.expect_int()?;
                self.expect(&TokenKind::RBracket)?;
                let hw = HalfOpenWindow::new(u, v).ok_or_else(|| {
                    AoError::new(
                        "parse",
                        ErrorCode::SyntaxError,
                        sp,
                        format!("invalid half-open window ({}, {}] (requires u < v)", u, v),
                    )
                })?;
                Ok((WindowKind::HalfOpen(hw), sp))
            }
            _ => Err(AoError::new(
                "parse",
                ErrorCode::UnexpectedToken,
                sp,
                format!("expected window literal [u, v] or (u, v], found {:?}", tok.kind),
            )),
        }
    }

    fn parse_window_decl(&mut self, is_contact: bool) -> Result<WindowDecl, AoError> {
        let sp = self.advance().span;
        let (name, _) = self.expect_ident()?;
        self.expect(&TokenKind::Eq)?;
        let (window, _) = self.parse_window_lit()?;
        self.expect(&TokenKind::Semi)?;
        Ok(WindowDecl {
            name,
            is_contact,
            window,
            span: sp,
        })
    }

    fn parse_causal(&mut self) -> Result<CausalDecl, AoError> {
        let sp = self.advance().span; // "causal"
        let mut k_contact = None;
        let mut k_retain = None;
        let mut k_response = None;
        self.expect(&TokenKind::LBrace)?;
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            let (k, ksp) = self.expect_ident()?;
            self.expect(&TokenKind::Eq)?;
            let (v, _) = self.expect_int()?;
            self.expect(&TokenKind::Semi)?;
            match k.as_str() {
                "k_contact" => k_contact = Some(v),
                "k_retain" => k_retain = Some(v),
                "k_response" => k_response = Some(v),
                _ => {
                    return Err(AoError::new(
                        "parse",
                        ErrorCode::UnexpectedToken,
                        ksp,
                        format!("unknown causal field '{}'", k),
                    ));
                }
            }
        }
        self.expect(&TokenKind::RBrace)?;
        self.expect(&TokenKind::Semi)?;
        Ok(CausalDecl {
            k_contact: k_contact.ok_or_else(|| {
                AoError::new("parse", ErrorCode::SyntaxError, sp, "missing k_contact")
            })?,
            k_retain: k_retain.ok_or_else(|| {
                AoError::new("parse", ErrorCode::SyntaxError, sp, "missing k_retain")
            })?,
            k_response: k_response.ok_or_else(|| {
                AoError::new("parse", ErrorCode::SyntaxError, sp, "missing k_response")
            })?,
            span: sp,
        })
    }

    fn parse_admit_prefix(&mut self) -> Result<AdmitPrefixDecl, AoError> {
        let sp = self.advance().span;
        let (name, _) = self.expect_ident()?;
        self.expect(&TokenKind::At)?;
        let (cut, _) = self.expect_int()?;
        self.expect(&TokenKind::Semi)?;
        Ok(AdmitPrefixDecl {
            name,
            cut,
            span: sp,
        })
    }

    fn parse_frg_link(&mut self) -> Result<FrgLinkDecl, AoError> {
        let sp = self.advance().span; // "between"
        let (name, _) = self.expect_ident()?;
        self.expect(&TokenKind::Colon)?;
        let (left_node, _) = self.expect_ident()?;
        self.expect(&TokenKind::BiArrow)?;
        let (right_node, _) = self.expect_ident()?;
        let (adm_kw, adm_sp) = self.expect_ident()?;
        if adm_kw != "adm" {
            return Err(AoError::new(
                "parse",
                ErrorCode::UnexpectedToken,
                adm_sp,
                "expected 'adm' in between declaration",
            ));
        }
        self.expect(&TokenKind::Eq)?;
        let (adm, _) = self.expect_int()?;
        let mut weight = 1i64;
        if let TokenKind::Ident(w_kw) = &self.peek().kind {
            if w_kw == "w" {
                self.advance();
                self.expect(&TokenKind::Eq)?;
                let (wv, _) = self.expect_int()?;
                weight = wv;
            }
        }
        self.expect(&TokenKind::Semi)?;
        Ok(FrgLinkDecl {
            name,
            left_node,
            right_node,
            adm,
            weight,
            span: sp,
        })
    }

    fn parse_permit(&mut self) -> Result<PermitDecl, AoError> {
        let sp = self.advance().span; // "permit"
        let (name, _) = self.expect_ident()?;
        self.expect(&TokenKind::LBrace)?;
        let mut issue_id = 0u64;
        let mut owner = String::new();
        let mut lineage = 0u64;
        let mut burden = 0i64;
        let mut cut = 0i64;
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            let (k, ksp) = self.expect_ident()?;
            self.expect(&TokenKind::Eq)?;
            match k.as_str() {
                "issue" => issue_id = self.expect_int()?.0.max(0) as u64,
                "owner" => owner = self.expect_ident()?.0,
                "lineage" => lineage = self.expect_int()?.0.max(0) as u64,
                "burden" => burden = self.expect_int()?.0,
                "cut" => cut = self.expect_int()?.0,
                _ => {
                    return Err(AoError::new(
                        "parse",
                        ErrorCode::UnexpectedToken,
                        ksp,
                        format!("unknown permit field '{}'", k),
                    ));
                }
            }
            self.expect(&TokenKind::Semi)?;
        }
        self.expect(&TokenKind::RBrace)?;
        self.expect(&TokenKind::Semi)?;
        Ok(PermitDecl {
            name,
            issue_id,
            owner,
            lineage,
            burden,
            cut,
            span: sp,
        })
    }

    fn parse_settle(&mut self) -> Result<SettleDecl, AoError> {
        let sp = self.advance().span; // "settle"
        let (packet_name, _) = self.expect_ident()?;
        self.expect(&TokenKind::LBrace)?;
        let mut permit_name = None;
        let mut surplus = 0i64;
        let mut surplus_only = false;
        let mut from_clip_walk = None;
        let mut clip_width = None;
        let mut grant = None;
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            let (k, ksp) = self.expect_ident()?;
            self.expect(&TokenKind::Eq)?;
            match k.as_str() {
                "permit" => {
                    let (pn, _) = self.expect_ident()?;
                    permit_name = Some(pn);
                }
                "surplus" | "X_shedding" => {
                    surplus = self.expect_int()?.0;
                }
                "surplus_only" => {
                    surplus_only = self.expect_int()?.0 != 0;
                }
                "from_clip_walk" => {
                    let (wn, _) = self.expect_ident()?;
                    from_clip_walk = Some(wn);
                }
                "clip_width" => {
                    clip_width = Some(self.expect_int()?.0);
                }
                "grant" => {
                    grant = Some(self.expect_int()?.0);
                }
                _ => {
                    return Err(AoError::new(
                        "parse",
                        ErrorCode::UnexpectedToken,
                        ksp,
                        format!("unknown settle field '{}'", k),
                    ));
                }
            }
            self.expect(&TokenKind::Semi)?;
        }
        self.expect(&TokenKind::RBrace)?;
        self.expect(&TokenKind::Semi)?;
        Ok(SettleDecl {
            packet_name,
            permit_name,
            surplus_only,
            surplus,
            from_clip_walk,
            clip_width,
            grant,
            span: sp,
        })
    }

    fn parse_observe(&mut self) -> Result<ObserveDecl, AoError> {
        let sp = self.advance().span; // "observe"
        let (sink_name, _) = self.expect_ident()?;
        self.expect(&TokenKind::LeftArrow)?;
        let (source_expr, _) = self.expect_ident()?;
        self.expect(&TokenKind::Semi)?;
        Ok(ObserveDecl {
            sink_name,
            source_expr,
            span: sp,
        })
    }

    fn parse_resonate(&mut self) -> Result<ResonateDecl, AoError> {
        let sp = self.advance().span; // "resonate"
        let (carrier_ref, _) = self.expect_ident()?;
        self.expect(&TokenKind::LBrace)?;
        let mut arms = Vec::new();
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            let arm_sp = self.peek().span;
            let pattern = self.parse_carrier_frame()?;
            self.expect(&TokenKind::FatArrow)?;
            let (offer_kw, osp) = self.expect_ident()?;
            if offer_kw != "offer" {
                return Err(AoError::new(
                    "parse",
                    ErrorCode::UnexpectedToken,
                    osp,
                    "expected 'offer' in resonate arm",
                ));
            }
            let (offer_target, _) = self.expect_ident()?;
            self.expect(&TokenKind::Semi)?;
            arms.push(ResonateArm {
                pattern,
                offer_target,
                span: arm_sp,
            });
        }
        self.expect(&TokenKind::RBrace)?;
        self.expect(&TokenKind::Semi)?;
        Ok(ResonateDecl {
            carrier_ref,
            arms,
            span: sp,
        })
    }

    fn parse_query(&mut self, kind: QueryKind) -> Result<QueryDecl, AoError> {
        let sp = self.advance().span; // ? or !
        let (op, op_sp) = self.expect_ident()?;
        if matches!(self.peek().kind, TokenKind::LParen) {
            return Err(AoError::new(
                "parse",
                ErrorCode::FunctionCallForbidden,
                op_sp,
                format!("function-call syntax '{}(...)' is forbidden; use declarative '{{ ... }}' record syntax", op),
            ));
        }
        self.expect(&TokenKind::LBrace)?;
        let mut fields = Vec::new();
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            let (key, fsp) = self.expect_ident()?;
            self.expect(&TokenKind::Eq)?;
            let value = self.parse_field_value()?;
            self.expect(&TokenKind::Semi)?;
            fields.push(NamedField {
                key,
                value,
                span: fsp,
            });
        }
        self.expect(&TokenKind::RBrace)?;
        self.expect(&TokenKind::Semi)?;
        Ok(QueryDecl {
            kind,
            op,
            fields,
            span: sp,
        })
    }

    fn parse_field_value(&mut self) -> Result<FieldValue, AoError> {
        let tok = self.peek();
        match &tok.kind {
            TokenKind::Int(v) => {
                let val = *v;
                self.advance();
                Ok(FieldValue::Int(val))
            }
            TokenKind::PosEps => {
                self.advance();
                Ok(FieldValue::Atom(CarrierAtom::POS))
            }
            TokenKind::NegEps => {
                self.advance();
                Ok(FieldValue::Atom(CarrierAtom::NEG))
            }
            TokenKind::ZeroH => {
                self.advance();
                Ok(FieldValue::Atom(CarrierAtom::HINGE))
            }
            TokenKind::ZeroD => {
                self.advance();
                Ok(FieldValue::Atom(CarrierAtom::DWELL))
            }
            TokenKind::Null => {
                self.advance();
                Ok(FieldValue::NullLit)
            }
            TokenKind::SelfKw => {
                self.advance();
                Ok(FieldValue::Role(BoundaryRole::SelfRole))
            }
            TokenKind::BetweenKw => {
                self.advance();
                Ok(FieldValue::Role(BoundaryRole::BetweenH1))
            }
            TokenKind::NotSelfKw => {
                self.advance();
                Ok(FieldValue::Role(BoundaryRole::NotSelf))
            }
            TokenKind::LParen => {
                let (w, _) = self.parse_window_lit()?;
                Ok(FieldValue::Window(w))
            }
            TokenKind::LBracket => {
                // Distinguish ClosedWindow `[u, v]` (exactly 2 ints) vs IntList `[a, b, c, ...]`
                if matches!(self.peek_n(1).kind, TokenKind::Int(_))
                    && matches!(self.peek_n(2).kind, TokenKind::Comma)
                    && matches!(self.peek_n(3).kind, TokenKind::Int(_))
                    && matches!(self.peek_n(4).kind, TokenKind::RBracket)
                {
                    let (w, _) = self.parse_window_lit()?;
                    Ok(FieldValue::Window(w))
                } else {
                    self.advance();
                    let mut list = Vec::new();
                    while !matches!(self.peek().kind, TokenKind::RBracket | TokenKind::Eof) {
                        let (v, _) = self.expect_int()?;
                        list.push(v);
                        if matches!(self.peek().kind, TokenKind::Comma) {
                            self.advance();
                        } else {
                            break;
                        }
                    }
                    self.expect(&TokenKind::RBracket)?;
                    Ok(FieldValue::IntList(list))
                }
            }
            TokenKind::MountPath(path) => {
                let p = path.clone();
                self.advance();
                Ok(FieldValue::Ident(p))
            }
            TokenKind::Ident(name) => {
                let s = name.clone();
                let sp = tok.span;
                self.advance();
                if matches!(self.peek().kind, TokenKind::LParen) {
                    return Err(AoError::new(
                        "parse",
                        ErrorCode::FunctionCallForbidden,
                        sp,
                        format!("function call '{}(...)' is forbidden (D1/G3)", s),
                    ));
                }
                if matches!(self.peek().kind, TokenKind::LBracket) {
                    return Err(AoError::new(
                        "parse",
                        ErrorCode::IndexForbiddenC04,
                        sp,
                        format!("positional indexing '{}[...]' is forbidden (C04=204)", s),
                    ));
                }
                Ok(FieldValue::Ident(s))
            }
            _ => Err(AoError::new(
                "parse",
                ErrorCode::UnexpectedToken,
                tok.span,
                format!("unexpected field value {:?}", tok.kind),
            )),
        }
    }

    fn expect_mount_path(&mut self) -> Result<(String, Span), AoError> {
        let tok = self.peek();
        match &tok.kind {
            TokenKind::MountPath(p) => {
                let s = p.clone();
                let sp = tok.span;
                self.advance();
                Ok((s, sp))
            }
            _ => Err(AoError::new(
                "parse",
                ErrorCode::UnexpectedToken,
                tok.span,
                format!("expected Plan 9 mount path (/...), found {:?}", tok.kind),
            )),
        }
    }

    fn parse_mount(&mut self, is_bind: bool) -> Result<MountDecl, AoError> {
        let sp = self.advance().span;
        let (path, _) = self.expect_mount_path()?;
        self.expect(&TokenKind::FatArrow)?;
        let (target, _) = self.expect_ident()?;
        self.expect(&TokenKind::Semi)?;
        Ok(MountDecl {
            path,
            target,
            is_bind,
            span: sp,
        })
    }

    fn parse_ctl(&mut self) -> Result<CtlDecl, AoError> {
        let sp = self.advance().span;
        let (path, _) = self.expect_mount_path()?;
        self.expect(&TokenKind::LBrace)?;
        let (key, _) = self.expect_ident()?;
        self.expect(&TokenKind::Eq)?;
        let (value, _) = self.expect_int()?;
        self.expect(&TokenKind::Semi)?;
        self.expect(&TokenKind::RBrace)?;
        self.expect(&TokenKind::Semi)?;
        Ok(CtlDecl {
            path,
            key,
            value,
            span: sp,
        })
    }

    fn parse_inject(&mut self) -> Result<InjectDecl, AoError> {
        let sp = self.advance().span;
        let (path, _) = self.expect_mount_path()?;
        self.expect(&TokenKind::LBrace)?;
        let mut capacity = 2usize;
        let mut burst = 4usize;
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            let (k, ksp) = self.expect_ident()?;
            self.expect(&TokenKind::Eq)?;
            let (v, _) = self.expect_int()?;
            self.expect(&TokenKind::Semi)?;
            match k.as_str() {
                "capacity" => capacity = v.max(1) as usize,
                "burst" => burst = v.max(0) as usize,
                _ => {
                    return Err(AoError::new(
                        "parse",
                        ErrorCode::UnexpectedToken,
                        ksp,
                        format!("unknown inject field '{}'", k),
                    ));
                }
            }
        }
        self.expect(&TokenKind::RBrace)?;
        self.expect(&TokenKind::Semi)?;
        Ok(InjectDecl {
            path,
            capacity,
            burst,
            span: sp,
        })
    }

    fn parse_rebalance(&mut self) -> Result<RebalanceDecl, AoError> {
        let sp = self.advance().span;
        let (name, _) = self.expect_ident()?;
        self.expect(&TokenKind::LBrace)?;
        let mut window = 6i64;
        let mut c_close = 12i64;
        let mut endo_cap = 2i64;
        let mut redir_cap = 2i64;
        let mut between_adm = 1i64;
        let mut gain = 2i64;
        let mut period = 3i64;
        let mut ring_capacity = 2usize;
        let mut burst = 5usize;
        let mut incoming = vec![8, 5, 4];
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            let (k, ksp) = self.expect_ident()?;
            self.expect(&TokenKind::Eq)?;
            if k == "incoming" {
                self.expect(&TokenKind::LBracket)?;
                let mut list = Vec::new();
                while !matches!(self.peek().kind, TokenKind::RBracket | TokenKind::Eof) {
                    list.push(self.expect_int()?.0);
                    if matches!(self.peek().kind, TokenKind::Comma) {
                        self.advance();
                    } else {
                        break;
                    }
                }
                self.expect(&TokenKind::RBracket)?;
                incoming = list;
            } else {
                let (v, _) = self.expect_int()?;
                match k.as_str() {
                    "window" => window = v,
                    "c_close" => c_close = v,
                    "endo_cap" => endo_cap = v,
                    "redir_cap" => redir_cap = v,
                    "between_adm" => between_adm = v,
                    "gain" => gain = v,
                    "period" => period = v,
                    "ring_capacity" => ring_capacity = v.max(1) as usize,
                    "burst" => burst = v.max(0) as usize,
                    _ => {
                        return Err(AoError::new(
                            "parse",
                            ErrorCode::UnexpectedToken,
                            ksp,
                            format!("unknown rebalance field '{}'", k),
                        ));
                    }
                }
            }
            self.expect(&TokenKind::Semi)?;
        }
        self.expect(&TokenKind::RBrace)?;
        self.expect(&TokenKind::Semi)?;
        Ok(RebalanceDecl {
            name,
            window,
            c_close,
            endo_cap,
            redir_cap,
            between_adm,
            gain,
            period,
            ring_capacity,
            burst,
            incoming,
            span: sp,
        })
    }

    fn parse_curl_loop(&mut self) -> Result<CurlLoopDecl, AoError> {
        let sp = self.advance().span; // "curl"
        let (name, _) = self.expect_ident()?;
        let (on_kw, on_sp) = self.expect_ident()?;
        if on_kw != "on" {
            return Err(AoError::new(
                "parse",
                ErrorCode::UnexpectedToken,
                on_sp,
                "expected 'on' after curl loop name",
            ));
        }
        let (boundary, _) = self.expect_ident()?;
        self.expect(&TokenKind::LBrace)?;
        let mut axis = Q4Axis::E1;
        let mut cycles = 1usize;
        let mut dwell_m = 0usize;
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            let (k, ksp) = self.expect_ident()?;
            self.expect(&TokenKind::Eq)?;
            match k.as_str() {
                "axis" => {
                    let (ax_s, ax_sp) = self.expect_ident()?;
                    axis = match ax_s.as_str() {
                        "e1" => Q4Axis::E1,
                        "e2" => Q4Axis::E2,
                        "e3" => Q4Axis::E3,
                        "e4" => Q4Axis::E4,
                        _ => {
                            return Err(AoError::new(
                                "parse",
                                ErrorCode::UnexpectedToken,
                                ax_sp,
                                format!("unknown axis '{}'", ax_s),
                            ));
                        }
                    };
                }
                "cycles" => cycles = self.expect_int()?.0.max(1) as usize,
                "dwell_m" => dwell_m = self.expect_int()?.0.max(0) as usize,
                _ => {
                    return Err(AoError::new(
                        "parse",
                        ErrorCode::UnexpectedToken,
                        ksp,
                        format!("unknown curl field '{}'", k),
                    ));
                }
            }
            self.expect(&TokenKind::Semi)?;
        }
        self.expect(&TokenKind::RBrace)?;
        self.expect(&TokenKind::Semi)?;
        Ok(CurlLoopDecl {
            name,
            boundary,
            axis,
            cycles,
            dwell_m,
            span: sp,
        })
    }

    fn parse_unspool(&mut self) -> Result<UnspoolDecl, AoError> {
        let sp = self.advance().span;
        let (name, _) = self.expect_ident()?;
        self.expect(&TokenKind::LBrace)?;
        let mut payload_seed = 42i64;
        let mut payload_len = 16usize;
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            let (k, ksp) = self.expect_ident()?;
            self.expect(&TokenKind::Eq)?;
            let (v, _) = self.expect_int()?;
            self.expect(&TokenKind::Semi)?;
            match k.as_str() {
                "seed" => payload_seed = v,
                "len" => payload_len = v.max(1) as usize,
                _ => {
                    return Err(AoError::new(
                        "parse",
                        ErrorCode::UnexpectedToken,
                        ksp,
                        format!("unknown unspool field '{}'", k),
                    ));
                }
            }
        }
        self.expect(&TokenKind::RBrace)?;
        self.expect(&TokenKind::Semi)?;
        Ok(UnspoolDecl {
            name,
            payload_seed,
            payload_len,
            span: sp,
        })
    }

    fn parse_respool(&mut self) -> Result<RespoolDecl, AoError> {
        let sp = self.advance().span;
        let (name, _) = self.expect_ident()?;
        self.expect(&TokenKind::LBrace)?;
        let mut from_unspool = String::new();
        let mut permit_name = None;
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            let (k, ksp) = self.expect_ident()?;
            self.expect(&TokenKind::Eq)?;
            match k.as_str() {
                "from" => from_unspool = self.expect_ident()?.0,
                "permit" => permit_name = Some(self.expect_ident()?.0),
                _ => {
                    return Err(AoError::new(
                        "parse",
                        ErrorCode::UnexpectedToken,
                        ksp,
                        format!("unknown respool field '{}'", k),
                    ));
                }
            }
            self.expect(&TokenKind::Semi)?;
        }
        self.expect(&TokenKind::RBrace)?;
        self.expect(&TokenKind::Semi)?;
        Ok(RespoolDecl {
            name,
            from_unspool,
            permit_name,
            span: sp,
        })
    }

    fn parse_retain_ref(&mut self) -> Result<RetainRefDecl, AoError> {
        let sp = self.advance().span;
        self.expect(&TokenKind::LBrace)?;
        let mut scratch_epoch = 0i64;
        let mut current_epoch = 0i64;
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            let (k, ksp) = self.expect_ident()?;
            self.expect(&TokenKind::Eq)?;
            let (v, _) = self.expect_int()?;
            self.expect(&TokenKind::Semi)?;
            match k.as_str() {
                "scratch_epoch" => scratch_epoch = v,
                "current_epoch" => current_epoch = v,
                _ => {
                    return Err(AoError::new(
                        "parse",
                        ErrorCode::UnexpectedToken,
                        ksp,
                        format!("unknown retain_ref field '{}'", k),
                    ));
                }
            }
        }
        self.expect(&TokenKind::RBrace)?;
        self.expect(&TokenKind::Semi)?;
        Ok(RetainRefDecl {
            scratch_epoch,
            current_epoch,
            span: sp,
        })
    }

    fn parse_arena_write(&mut self) -> Result<ArenaWriteDecl, AoError> {
        let sp = self.advance().span;
        self.expect(&TokenKind::LBrace)?;
        let mut caller = String::new();
        let mut target = String::new();
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            let (k, ksp) = self.expect_ident()?;
            self.expect(&TokenKind::Eq)?;
            let (v, _) = self.expect_ident()?;
            self.expect(&TokenKind::Semi)?;
            match k.as_str() {
                "caller" => caller = v,
                "target" => target = v,
                _ => {
                    return Err(AoError::new(
                        "parse",
                        ErrorCode::UnexpectedToken,
                        ksp,
                        format!("unknown arena_write field '{}'", k),
                    ));
                }
            }
        }
        self.expect(&TokenKind::RBrace)?;
        self.expect(&TokenKind::Semi)?;
        Ok(ArenaWriteDecl {
            caller,
            target,
            span: sp,
        })
    }

    fn parse_bypass(&mut self) -> Result<BypassDecl, AoError> {
        let sp = self.advance().span;
        self.expect(&TokenKind::LBrace)?;
        let (k, ksp) = self.expect_ident()?;
        if k != "path" {
            return Err(AoError::new(
                "parse",
                ErrorCode::UnexpectedToken,
                ksp,
                "expected 'path' in bypass_outer",
            ));
        }
        self.expect(&TokenKind::Eq)?;
        let (path, _) = self.expect_mount_path()?;
        self.expect(&TokenKind::Semi)?;
        self.expect(&TokenKind::RBrace)?;
        self.expect(&TokenKind::Semi)?;
        Ok(BypassDecl { path, span: sp })
    }

    fn parse_target(&mut self) -> Result<TargetDecl, AoError> {
        let sp = self.advance().span;
        let (profile, _) = self.expect_ident()?;
        self.expect(&TokenKind::LBrace)?;
        let mut wx_mode = "rx".to_string();
        let mut opcode = None;
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            let (k, ksp) = self.expect_ident()?;
            self.expect(&TokenKind::Eq)?;
            let (v, _) = self.expect_ident()?;
            self.expect(&TokenKind::Semi)?;
            match k.as_str() {
                "wx" => wx_mode = v,
                "op" => opcode = Some(v),
                _ => {
                    return Err(AoError::new(
                        "parse",
                        ErrorCode::UnexpectedToken,
                        ksp,
                        format!("unknown target field '{}'", k),
                    ));
                }
            }
        }
        self.expect(&TokenKind::RBrace)?;
        self.expect(&TokenKind::Semi)?;
        Ok(TargetDecl {
            profile,
            wx_mode,
            opcode,
            span: sp,
        })
    }

    fn parse_t3b_insert(&mut self) -> Result<T3bInsertDecl, AoError> {
        let sp = self.advance().span;
        self.expect(&TokenKind::LBrace)?;
        let (k, ksp) = self.expect_ident()?;
        if k != "source" {
            return Err(AoError::new(
                "parse",
                ErrorCode::UnexpectedToken,
                ksp,
                "expected 'source' in t3b_insert",
            ));
        }
        self.expect(&TokenKind::Eq)?;
        let (source_kind, _) = self.expect_ident()?;
        self.expect(&TokenKind::Semi)?;
        self.expect(&TokenKind::RBrace)?;
        self.expect(&TokenKind::Semi)?;
        Ok(T3bInsertDecl {
            source_kind,
            span: sp,
        })
    }

    fn parse_octave_close(&mut self) -> Result<OctaveCloseDecl, AoError> {
        let sp = self.advance().span;
        self.expect(&TokenKind::LBrace)?;
        let (k, ksp) = self.expect_ident()?;
        if k != "packet" {
            return Err(AoError::new(
                "parse",
                ErrorCode::UnexpectedToken,
                ksp,
                "expected 'packet' in octave_close",
            ));
        }
        self.expect(&TokenKind::Eq)?;
        let (packet_ref, _) = self.expect_ident()?;
        self.expect(&TokenKind::Semi)?;
        self.expect(&TokenKind::RBrace)?;
        self.expect(&TokenKind::Semi)?;
        Ok(OctaveCloseDecl {
            packet_ref,
            span: sp,
        })
    }

    fn parse_carrier_from_counts(&mut self) -> Result<CarrierFromCountsDecl, AoError> {
        let sp = self.advance().span;
        self.expect(&TokenKind::LBrace)?;
        let (k, ksp) = self.expect_ident()?;
        if k != "counts" {
            return Err(AoError::new(
                "parse",
                ErrorCode::UnexpectedToken,
                ksp,
                "expected 'counts' in carrier_from_counts",
            ));
        }
        self.expect(&TokenKind::Eq)?;
        let (counts_ref, _) = self.expect_ident()?;
        self.expect(&TokenKind::Semi)?;
        self.expect(&TokenKind::RBrace)?;
        self.expect(&TokenKind::Semi)?;
        Ok(CarrierFromCountsDecl {
            counts_ref,
            span: sp,
        })
    }

    fn parse_hw_jit(&mut self) -> Result<HwJitDecl, AoError> {
        let sp = self.advance().span;
        let (name, _) = self.expect_ident()?;
        self.expect(&TokenKind::LBrace)?;
        let mut caps_profile = "minimal".to_string();
        let mut requested_tier = "auto".to_string();
        let mut promote_max_rho_d = 2i64;
        let mut demote_min_rho_d = 8i64;
        let mut min_confirm_beats = 2u32;
        let mut rapl_source = "none".to_string();
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            let (k, ksp) = self.expect_ident()?;
            self.expect(&TokenKind::Eq)?;
            match k.as_str() {
                "caps" => {
                    let (v, _) = self.expect_ident()?;
                    caps_profile = v;
                }
                "tier" => {
                    let (v, _) = self.expect_ident()?;
                    requested_tier = v;
                }
                "promote_max_rho_d" => {
                    let (v, _) = self.expect_int()?;
                    promote_max_rho_d = v;
                }
                "demote_min_rho_d" => {
                    let (v, _) = self.expect_int()?;
                    demote_min_rho_d = v;
                }
                "min_confirm_beats" => {
                    let (v, _) = self.expect_int()?;
                    min_confirm_beats = v.max(1) as u32;
                }
                "rapl_source" => {
                    let (v, _) = self.expect_ident()?;
                    rapl_source = v;
                }
                _ => {
                    return Err(AoError::new(
                        "parse",
                        ErrorCode::UnexpectedToken,
                        ksp,
                        format!("unknown hw_jit field '{}'", k),
                    ));
                }
            }
            self.expect(&TokenKind::Semi)?;
        }
        self.expect(&TokenKind::RBrace)?;
        self.expect(&TokenKind::Semi)?;
        Ok(HwJitDecl {
            name,
            caps_profile,
            requested_tier,
            promote_max_rho_d,
            demote_min_rho_d,
            min_confirm_beats,
            rapl_source,
            span: sp,
        })
    }

    fn parse_fused_cut(&mut self) -> Result<FusedCutDecl, AoError> {
        let sp = self.advance().span;
        let (name, _) = self.expect_ident()?;
        self.expect(&TokenKind::LBrace)?;
        let mut tier = "tier2".to_string();
        let mut ops_len = 16usize;
        let mut jump_target = "bounded_insn".to_string();
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            let (k, ksp) = self.expect_ident()?;
            self.expect(&TokenKind::Eq)?;
            match k.as_str() {
                "tier" => {
                    let (v, _) = self.expect_ident()?;
                    tier = v;
                }
                "ops_len" => {
                    let (v, _) = self.expect_int()?;
                    ops_len = v.max(0) as usize;
                }
                "jump_target" => {
                    let (v, _) = self.expect_ident()?;
                    jump_target = v;
                }
                _ => {
                    return Err(AoError::new(
                        "parse",
                        ErrorCode::UnexpectedToken,
                        ksp,
                        format!("unknown fused_cut field '{}'", k),
                    ));
                }
            }
            self.expect(&TokenKind::Semi)?;
        }
        self.expect(&TokenKind::RBrace)?;
        self.expect(&TokenKind::Semi)?;
        Ok(FusedCutDecl {
            name,
            tier,
            ops_len,
            jump_target,
            span: sp,
        })
    }

    fn parse_live_hw_loop(&mut self) -> Result<LiveHwLoopDecl, AoError> {
        let sp = self.advance().span;
        let (name, _) = self.expect_ident()?;
        self.expect(&TokenKind::LBrace)?;
        let mut caps_profile = "live_host".to_string();
        let mut ctl_check = "verified".to_string();
        let mut promote_max_rho_d = 4i64;
        let mut demote_min_rho_d = 12i64;
        let mut min_confirm_beats = 2u32;
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            let (k, ksp) = self.expect_ident()?;
            self.expect(&TokenKind::Eq)?;
            match k.as_str() {
                "caps" => {
                    let (v, _) = self.expect_ident()?;
                    caps_profile = v;
                }
                "ctl_check" => {
                    let (v, _) = self.expect_ident()?;
                    ctl_check = v;
                }
                "promote_max_rho_d" => {
                    let (v, _) = self.expect_int()?;
                    promote_max_rho_d = v;
                }
                "demote_min_rho_d" => {
                    let (v, _) = self.expect_int()?;
                    demote_min_rho_d = v;
                }
                "min_confirm_beats" => {
                    let (v, _) = self.expect_int()?;
                    min_confirm_beats = v.max(0) as u32;
                }
                _ => {
                    return Err(AoError::new(
                        "parse",
                        ErrorCode::UnexpectedToken,
                        ksp,
                        format!("unknown live_hw_loop field '{}'", k),
                    ));
                }
            }
            self.expect(&TokenKind::Semi)?;
        }
        self.expect(&TokenKind::RBrace)?;
        self.expect(&TokenKind::Semi)?;
        Ok(LiveHwLoopDecl {
            name,
            caps_profile,
            ctl_check,
            promote_max_rho_d,
            demote_min_rho_d,
            min_confirm_beats,
            span: sp,
        })
    }

    fn parse_bare_metal_probe(&mut self) -> Result<BareMetalProbeDecl, AoError> {
        let sp = self.advance().span;
        let (name, _) = self.expect_ident()?;
        self.expect(&TokenKind::LBrace)?;
        let mut landlock_mode = "enabled".to_string();
        let mut rapl_mode = "passive_q_ext".to_string();
        let mut kit_offline = true;
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            let (k, ksp) = self.expect_ident()?;
            self.expect(&TokenKind::Eq)?;
            match k.as_str() {
                "landlock" => {
                    let (v, _) = self.expect_ident()?;
                    landlock_mode = v;
                }
                "rapl" => {
                    let (v, _) = self.expect_ident()?;
                    rapl_mode = v;
                }
                "kit_offline" => {
                    let (v, _) = self.expect_ident()?;
                    kit_offline = v == "required" || v == "enabled";
                }
                _ => {
                    return Err(AoError::new(
                        "parse",
                        ErrorCode::UnexpectedToken,
                        ksp,
                        format!("unknown bare_metal_probe field '{}'", k),
                    ));
                }
            }
            self.expect(&TokenKind::Semi)?;
        }
        self.expect(&TokenKind::RBrace)?;
        self.expect(&TokenKind::Semi)?;
        Ok(BareMetalProbeDecl {
            name,
            landlock_mode,
            rapl_mode,
            kit_offline,
            span: sp,
        })
    }

    fn parse_multicore_mesh(&mut self) -> Result<MulticoreMeshDecl, AoError> {
        let sp = self.advance().span;
        let (name, _) = self.expect_ident()?;
        self.expect(&TokenKind::LBrace)?;
        let mut cores = 2usize;
        let mut cuts = 1000usize;
        let mut packets_per_open_cut = 100usize;
        let mut causal_mode = "dual_deterministic_and_live".to_string();
        let mut sync_kind = "wait_free_spsc".to_string();
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            let (k, ksp) = self.expect_ident()?;
            self.expect(&TokenKind::Eq)?;
            match k.as_str() {
                "cores" => cores = self.expect_int()?.0.max(1) as usize,
                "cuts" => cuts = self.expect_int()?.0.max(1) as usize,
                "packets_per_open_cut" => {
                    packets_per_open_cut = self.expect_int()?.0.max(1) as usize
                }
                "causal_mode" => causal_mode = self.expect_ident()?.0,
                "sync_kind" => sync_kind = self.expect_ident()?.0,
                _ => {
                    return Err(AoError::new(
                        "parse",
                        ErrorCode::UnexpectedToken,
                        ksp,
                        format!("unknown multicore_mesh field '{}'", k),
                    ));
                }
            }
            self.expect(&TokenKind::Semi)?;
        }
        self.expect(&TokenKind::RBrace)?;
        self.expect(&TokenKind::Semi)?;
        Ok(MulticoreMeshDecl {
            name,
            cores,
            cuts,
            packets_per_open_cut,
            causal_mode,
            sync_kind,
            span: sp,
        })
    }

    fn parse_elastic_mem(&mut self) -> Result<ElasticMemDecl, AoError> {
        let sp = self.advance().span;
        let (name, _) = self.expect_ident()?;
        self.expect(&TokenKind::LBrace)?;
        let mut mount_path = "/between/mem".to_string();
        let mut ctl_path = "/ctl/mem".to_string();
        let mut baseline_extents = 1usize;
        let mut burst_extents = 4usize;
        let mut grow_high_folds = 8u32;
        let mut shrink_low_folds = 2u32;
        let mut cooldown_beats = 4u32;
        let mut compaction_keys = 10_240usize;
        let mut compaction_node_cap = 256usize;
        let mut force_grow_when_clamped = false;

        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            let (k, ksp) = self.expect_ident()?;
            self.expect(&TokenKind::Eq)?;
            match k.as_str() {
                "mount" => {
                    let (p, _) = self.expect_mount_path()?;
                    mount_path = p;
                }
                "ctl" => {
                    let (p, _) = self.expect_mount_path()?;
                    ctl_path = p;
                }
                "baseline_extents" => {
                    let (v, _) = self.expect_int()?;
                    baseline_extents = v.max(1) as usize;
                }
                "burst_extents" => {
                    let (v, _) = self.expect_int()?;
                    burst_extents = v.max(1) as usize;
                }
                "grow_high_folds" => {
                    let (v, _) = self.expect_int()?;
                    grow_high_folds = v.max(1) as u32;
                }
                "shrink_low_folds" => {
                    let (v, _) = self.expect_int()?;
                    shrink_low_folds = v.max(0) as u32;
                }
                "cooldown_beats" => {
                    let (v, _) = self.expect_int()?;
                    cooldown_beats = v.max(1) as u32;
                }
                "compaction_keys" => {
                    let (v, _) = self.expect_int()?;
                    compaction_keys = v.max(1) as usize;
                }
                "compaction_node_cap" => {
                    let (v, _) = self.expect_int()?;
                    compaction_node_cap = v.max(16) as usize;
                }
                "force_grow_when_clamped" => {
                    let (v, _) = self.expect_ident()?;
                    force_grow_when_clamped = v == "true" || v == "force";
                }
                _ => {
                    return Err(AoError::new(
                        "parse",
                        ErrorCode::UnexpectedToken,
                        ksp,
                        format!("unknown elastic_mem field '{}'", k),
                    ));
                }
            }
            self.expect(&TokenKind::Semi)?;
        }
        self.expect(&TokenKind::RBrace)?;
        self.expect(&TokenKind::Semi)?;
        Ok(ElasticMemDecl {
            name,
            mount_path,
            ctl_path,
            baseline_extents,
            burst_extents,
            grow_high_folds,
            shrink_low_folds,
            cooldown_beats,
            compaction_keys,
            compaction_node_cap,
            force_grow_when_clamped,
            span: sp,
        })
    }

    fn parse_store_beat(&mut self) -> Result<StoreBeatDecl, AoError> {
        let sp = self.advance().span;
        let (name, _) = self.expect_ident()?;
        self.expect(&TokenKind::LBrace)?;
        let mut mount_path = "/between/store".to_string();
        let mut ctl_path = "/ctl/store".to_string();
        let mut observe_path = "/observe/store".to_string();
        let mut surface_mode = "relational_envelope".to_string();
        let mut min_residency_beats = 4u32;
        let mut spill_high_folds = 12u32;
        let mut recall_low_folds = 4u32;
        let mut cold_envelopes = 16usize;
        let mut oscillation_beats = 64usize;
        let mut write_budget_blocks = 5u64;

        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            let (k, ksp) = self.expect_ident()?;
            self.expect(&TokenKind::Eq)?;
            match k.as_str() {
                "mount" => {
                    let (p, _) = self.expect_mount_path()?;
                    mount_path = p;
                }
                "ctl" => {
                    let (p, _) = self.expect_mount_path()?;
                    ctl_path = p;
                }
                "observe" => {
                    let (p, _) = self.expect_mount_path()?;
                    observe_path = p;
                }
                "surface" => {
                    let (v, _) = self.expect_ident()?;
                    surface_mode = v;
                }
                "lba_sector" | "erase_block" | "page_4k" | "nvme_wear" => {
                    let _ = self.expect_int()?;
                    surface_mode = format!("physical_leak_{}", k);
                }
                "min_residency_beats" => {
                    let (v, _) = self.expect_int()?;
                    min_residency_beats = v.max(1) as u32;
                }
                "spill_high_folds" => {
                    let (v, _) = self.expect_int()?;
                    spill_high_folds = v.max(1) as u32;
                }
                "recall_low_folds" => {
                    let (v, _) = self.expect_int()?;
                    recall_low_folds = v.max(0) as u32;
                }
                "cold_envelopes" => {
                    let (v, _) = self.expect_int()?;
                    cold_envelopes = v.max(4) as usize;
                }
                "oscillation_beats" => {
                    let (v, _) = self.expect_int()?;
                    oscillation_beats = v.max(8) as usize;
                }
                "write_budget_blocks" => {
                    let (v, _) = self.expect_int()?;
                    write_budget_blocks = v.max(1) as u64;
                }
                _ => {
                    return Err(AoError::new(
                        "parse",
                        ErrorCode::UnexpectedToken,
                        ksp,
                        format!("unknown store_beat field '{}'", k),
                    ));
                }
            }
            self.expect(&TokenKind::Semi)?;
        }
        self.expect(&TokenKind::RBrace)?;
        self.expect(&TokenKind::Semi)?;
        Ok(StoreBeatDecl {
            name,
            mount_path,
            ctl_path,
            observe_path,
            surface_mode,
            min_residency_beats,
            spill_high_folds,
            recall_low_folds,
            cold_envelopes,
            oscillation_beats,
            write_budget_blocks,
            span: sp,
        })
    }
}
