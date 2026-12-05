//! F-02.5 (#173): cámara 2D del grafo inmersivo.
//!
//! Lógica pura (sin DOM) para el zoom centrado en el cursor, el paneo, el ajuste al
//! contenido y el vuelo animado hacia una estación. La UI aplica el resultado como
//! `translate3d(x, y, 0) scale(k)`; nunca recalcula el layout por frame.
//!
//! Convención: `pantalla = mundo * k + (x, y)`.

/// Zoom mínimo permitido.
pub const MIN_ZOOM: f64 = 0.2;
/// Zoom máximo permitido.
pub const MAX_ZOOM: f64 = 4.0;

/// Punto 2D en píxeles.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

/// Rectángulo alineado con los ejes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub const fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }

    pub fn center(&self) -> Point {
        Point::new(self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
}

/// Estado de la cámara: traslación en pantalla y escala.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub x: f64,
    pub y: f64,
    pub k: f64,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            k: 1.0,
        }
    }
}

/// Acota un zoom a `[MIN_ZOOM, MAX_ZOOM]`; los valores no finitos vuelven a `1`.
pub fn clamp_zoom(k: f64) -> f64 {
    if !k.is_finite() {
        return 1.0;
    }
    k.clamp(MIN_ZOOM, MAX_ZOOM)
}

impl Camera {
    /// Convierte un punto de pantalla (relativo al lienzo) a coordenadas del mundo.
    pub fn screen_to_world(&self, p: Point) -> Point {
        Point::new((p.x - self.x) / self.k, (p.y - self.y) / self.k)
    }

    /// Convierte un punto del mundo a coordenadas de pantalla.
    pub fn world_to_screen(&self, p: Point) -> Point {
        Point::new(p.x * self.k + self.x, p.y * self.k + self.y)
    }

    /// Multiplica el zoom por `factor` manteniendo fijo el punto `anchor` de la pantalla.
    pub fn zoom_at(&self, anchor: Point, factor: f64) -> Camera {
        let k = clamp_zoom(self.k * factor);
        let world = self.screen_to_world(anchor);
        Camera {
            x: anchor.x - world.x * k,
            y: anchor.y - world.y * k,
            k,
        }
    }

    /// Desplaza la cámara en píxeles de pantalla.
    pub fn pan(&self, dx: f64, dy: f64) -> Camera {
        Camera {
            x: self.x + dx,
            y: self.y + dy,
            k: self.k,
        }
    }

    /// Zona del mundo visible en un viewport de `w × h` píxeles.
    pub fn visible_world(&self, w: f64, h: f64) -> Rect {
        let tl = self.screen_to_world(Point::new(0.0, 0.0));
        Rect::new(tl.x, tl.y, w / self.k, h / self.k)
    }

    /// Cámara que centra el punto del mundo `p` en el viewport con el zoom `k`.
    pub fn centered_on(p: Point, k: f64, viewport: Rect) -> Camera {
        let k = clamp_zoom(k);
        let c = viewport.center();
        Camera {
            x: c.x - p.x * k,
            y: c.y - p.y * k,
            k,
        }
    }
}

/// Cámara que encaja `bounds` (mundo) dentro de `viewport` (pantalla) con `padding`.
///
/// El zoom nunca supera `1` al ajustar: un grafo pequeño no se amplía hasta pixelarse.
/// Si el contenido es mucho más alto que ancho (historiales largos), se ajusta al ancho
/// y se alinea arriba para que el usuario empiece por los commits recientes.
pub fn fit(bounds: Rect, viewport: Rect, padding: f64) -> Camera {
    let avail_w = (viewport.w - padding * 2.0).max(1.0);
    let avail_h = (viewport.h - padding * 2.0).max(1.0);
    if bounds.w <= 0.0 || bounds.h <= 0.0 {
        return Camera {
            x: viewport.x + padding - bounds.x,
            y: viewport.y + padding - bounds.y,
            k: 1.0,
        };
    }
    let kx = avail_w / bounds.w;
    let ky = avail_h / bounds.h;
    let whole = kx.min(ky).min(1.0);
    if whole >= MIN_ZOOM {
        let k = whole;
        let x = viewport.x + (viewport.w - bounds.w * k) / 2.0 - bounds.x * k;
        let y = viewport.y + (viewport.h - bounds.h * k) / 2.0 - bounds.y * k;
        return Camera { x, y, k };
    }
    // Demasiado alto para verlo entero: ancho completo y arriba del todo.
    let k = clamp_zoom(kx.min(1.0));
    Camera {
        x: viewport.x + (viewport.w - bounds.w * k) / 2.0 - bounds.x * k,
        y: viewport.y + padding - bounds.y * k,
        k,
    }
}

/// Curva de easing suave (cúbica in-out) en `[0, 1]`.
pub fn ease_in_out(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

/// Interpolación de cámara para el vuelo: el zoom se interpola en escala logarítmica
/// para que acercar y alejar se perciban igual de rápidos.
pub fn fly_to(from: Camera, to: Camera, t: f64) -> Camera {
    let e = ease_in_out(t);
    if e >= 1.0 {
        return to;
    }
    let k = (from.k.ln() + (to.k.ln() - from.k.ln()) * e).exp();
    Camera {
        x: from.x + (to.x - from.x) * e,
        y: from.y + (to.y - from.y) * e,
        k,
    }
}

/// Factor de zoom para un evento de rueda (`deltaY` en píxeles).
/// Normaliza la rueda clásica y el trackpad para que ambos se sientan suaves.
pub fn wheel_factor(delta_y: f64) -> f64 {
    let d = delta_y.clamp(-240.0, 240.0);
    (-d * 0.0022).exp()
}

/// Paso del paneo con inercia: aplica rozamiento a la velocidad (px/frame).
/// Devuelve `None` cuando la velocidad ya es despreciable.
pub fn inertia_step(vx: f64, vy: f64, friction: f64) -> Option<(f64, f64)> {
    let nx = vx * friction;
    let ny = vy * friction;
    if nx.hypot(ny) < 0.15 {
        None
    } else {
        Some((nx, ny))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn f_02_5_screen_y_world_son_inversas() {
        let cam = Camera {
            x: 40.0,
            y: -20.0,
            k: 1.5,
        };
        let p = Point::new(123.0, 456.0);
        let back = cam.world_to_screen(cam.screen_to_world(p));
        assert!(close(back.x, p.x) && close(back.y, p.y));
    }

    #[test]
    fn f_02_5_el_zoom_mantiene_fijo_el_punto_bajo_el_cursor() {
        let cam = Camera {
            x: 10.0,
            y: 30.0,
            k: 1.0,
        };
        let anchor = Point::new(300.0, 200.0);
        let before = cam.screen_to_world(anchor);
        let zoomed = cam.zoom_at(anchor, 2.0);
        let after = zoomed.screen_to_world(anchor);
        assert!(close(zoomed.k, 2.0));
        assert!(close(before.x, after.x) && close(before.y, after.y));
    }

    #[test]
    fn f_02_5_el_zoom_respeta_los_limites() {
        let cam = Camera::default();
        assert!(close(cam.zoom_at(Point::new(0.0, 0.0), 100.0).k, MAX_ZOOM));
        assert!(close(cam.zoom_at(Point::new(0.0, 0.0), 0.0001).k, MIN_ZOOM));
        assert!(close(clamp_zoom(f64::NAN), 1.0));
    }

    #[test]
    fn f_02_5_en_el_limite_el_punto_sigue_estable() {
        let cam = Camera {
            x: 0.0,
            y: 0.0,
            k: MAX_ZOOM,
        };
        let anchor = Point::new(50.0, 80.0);
        let z = cam.zoom_at(anchor, 3.0);
        assert_eq!(z, cam);
    }

    #[test]
    fn f_02_5_ajustar_centra_un_grafo_pequeno_sin_ampliarlo() {
        let cam = fit(
            Rect::new(0.0, 0.0, 200.0, 100.0),
            Rect::new(0.0, 0.0, 1000.0, 600.0),
            20.0,
        );
        assert!(close(cam.k, 1.0));
        assert!(close(cam.x, 400.0));
        assert!(close(cam.y, 250.0));
    }

    #[test]
    fn f_02_5_ajustar_encaja_un_grafo_grande() {
        let cam = fit(
            Rect::new(0.0, 0.0, 2000.0, 1000.0),
            Rect::new(0.0, 0.0, 1000.0, 600.0),
            0.0,
        );
        assert!(close(cam.k, 0.5));
        let tl = cam.world_to_screen(Point::new(0.0, 0.0));
        let br = cam.world_to_screen(Point::new(2000.0, 1000.0));
        assert!(tl.x >= -1e-6 && br.x <= 1000.0 + 1e-6);
        assert!(tl.y >= -1e-6 && br.y <= 600.0 + 1e-6);
    }

    #[test]
    fn f_02_5_un_historial_muy_largo_se_ajusta_al_ancho_y_arriba() {
        let cam = fit(
            Rect::new(0.0, 0.0, 400.0, 100_000.0),
            Rect::new(0.0, 0.0, 1000.0, 600.0),
            24.0,
        );
        assert!(close(cam.k, 1.0));
        assert!(close(cam.y, 24.0));
    }

    #[test]
    fn f_02_5_el_vuelo_empieza_y_termina_en_las_camaras_dadas() {
        let a = Camera {
            x: 0.0,
            y: 0.0,
            k: 0.5,
        };
        let b = Camera {
            x: 100.0,
            y: -50.0,
            k: 2.0,
        };
        assert_eq!(fly_to(a, b, 0.0), a);
        assert_eq!(fly_to(a, b, 1.0), b);
        let mid = fly_to(a, b, 0.5);
        assert!(
            close(mid.k, 1.0),
            "zoom logarítmico: la media de 0.5 y 2 es 1"
        );
        assert!(close(mid.x, 50.0));
    }

    #[test]
    fn f_02_5_centrar_pone_el_punto_en_el_centro_del_viewport() {
        let vp = Rect::new(0.0, 0.0, 800.0, 600.0);
        let cam = Camera::centered_on(Point::new(1000.0, 2000.0), 2.0, vp);
        let s = cam.world_to_screen(Point::new(1000.0, 2000.0));
        assert!(close(s.x, 400.0) && close(s.y, 300.0));
    }

    #[test]
    fn f_02_5_la_zona_visible_depende_del_zoom() {
        let cam = Camera {
            x: -100.0,
            y: -200.0,
            k: 2.0,
        };
        let r = cam.visible_world(800.0, 600.0);
        assert!(close(r.x, 50.0) && close(r.y, 100.0));
        assert!(close(r.w, 400.0) && close(r.h, 300.0));
    }

    #[test]
    fn f_02_5_la_rueda_acerca_hacia_arriba_y_aleja_hacia_abajo() {
        assert!(wheel_factor(-100.0) > 1.0);
        assert!(wheel_factor(100.0) < 1.0);
        assert!(close(wheel_factor(0.0), 1.0));
        assert!(close(wheel_factor(10_000.0), wheel_factor(240.0)));
    }

    #[test]
    fn f_02_5_la_inercia_se_detiene() {
        let mut v = Some((20.0, 0.0));
        let mut steps = 0;
        while let Some((vx, vy)) = v {
            v = inertia_step(vx, vy, 0.9);
            steps += 1;
            assert!(steps < 200);
        }
        assert!(steps > 5);
    }

    #[test]
    fn f_02_5_el_easing_es_monotono_y_acotado() {
        let mut prev = 0.0;
        for i in 0..=20 {
            let v = ease_in_out(f64::from(i) / 20.0);
            assert!(v >= prev - 1e-9 && (0.0..=1.0).contains(&v));
            prev = v;
        }
    }
}
