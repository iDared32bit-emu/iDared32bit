/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
// Plays games' movies full screen with AVKit, for
// src/frameworks/media_player/movie_player.rs.

import AVFoundation
import AVKit
import UIKit

private enum Movie {
    nonisolated(unsafe) static var controller: MovieViewController?
    nonisolated(unsafe) static var window: MovieWindow?
    nonisolated(unsafe) static var endObserver: NSObjectProtocol?
}

/// The movie's window. A movie without controls can let touches through to
/// the game's window below, as on iPhone OS 3.2 (e.g. to skip the movie).
private final class MovieWindow: UIWindow {
    var passesTouches = false

    override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
        let view = super.hitTest(point, with: event)
        if passesTouches {
            // Except our close button.
            guard let close = Movie.controller?.close, let view,
                  view.isDescendant(of: close) else {
                return nil
            }
            return view
        }
        // In the game's view, only the movie's own controls take touches.
        if let controller = Movie.controller, controller.embedded != nil {
            let inside = view?.isDescendant(of: controller.content) ?? false
            return controller.controls && inside ? view : nil
        }
        return view
    }
}

/// Holds the player, in its own window over SDL's, which SDL can't cover
/// when it swaps its GL views. It's turned to the orientation the game
/// asked for: some games' movies are made sideways for iPhone OS 3's
/// landscape player. The interface itself keeps the game's orientations,
/// the only ones iOS allows while it's running, so the player is turned
/// within it instead.
private final class MovieViewController: UIViewController {
    let player = AVPlayerViewController()
    let content = UIView()
    /// `.unknown` for the game's own.
    var orientation = UIInterfaceOrientation.unknown
    /// The game's orientations (SDL's view controller's).
    var allowed = UIInterfaceOrientationMask.all
    var controls = true
    /// Also shown for full-screen movies without controls, so they can be
    /// skipped, though iPhone OS had no way to.
    var close: UIButton?
    /// The game's view's top-left, top-right and bottom-left corners, if
    /// the movie plays in it instead of full screen.
    var embedded: (CGPoint, CGPoint, CGPoint)? {
        didSet {
            view.backgroundColor = embedded == nil ? .black : .clear
            view.setNeedsLayout()
        }
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .black
        view.addSubview(content)
        addChild(player)
        player.view.frame = content.bounds
        player.view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        content.addSubview(player.view)
        player.didMove(toParent: self)
        player.showsPlaybackControls = controls
        // AVKit only has its own close button when presented by itself.
        let close = UIButton(type: .close, primaryAction: UIAction { _ in
            idaredMovieStop()
        })
        close.translatesAutoresizingMaskIntoConstraints = false
        content.addSubview(close)
        NSLayoutConstraint.activate([
            close.leadingAnchor.constraint(
                equalTo: content.leadingAnchor,
                constant: 24,
            ),
            close.topAnchor.constraint(equalTo: content.topAnchor, constant: 24),
        ])
        self.close = close
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        close?.isHidden = !controls && embedded != nil
        if let corners = embedded {
            let (topLeft, topRight, bottomLeft) = corners
            let across = CGPoint(
                x: topRight.x - topLeft.x,
                y: topRight.y - topLeft.y,
            )
            let down = CGPoint(
                x: bottomLeft.x - topLeft.x,
                y: bottomLeft.y - topLeft.y,
            )
            content.transform = .identity
            content.bounds = CGRect(
                x: 0,
                y: 0,
                width: hypot(across.x, across.y),
                height: hypot(down.x, down.y),
            )
            content.center = CGPoint(
                x: (topRight.x + bottomLeft.x) / 2,
                y: (topRight.y + bottomLeft.y) / 2,
            )
            content.transform = CGAffineTransform(
                rotationAngle: atan2(across.y, across.x),
            )
            return
        }
        let current = view.window?.windowScene?.effectiveGeometry
            .interfaceOrientation ?? .unknown
        let turn = orientation == .unknown || current == .unknown
            ? 0 : angle(orientation) - angle(current)
        var size = view.bounds.size
        if Int((abs(turn) / (.pi / 2)).rounded()) % 2 == 1 {
            size = CGSize(width: size.height, height: size.width)
        }
        content.transform = .identity
        content.bounds = CGRect(origin: .zero, size: size)
        content.center = CGPoint(x: view.bounds.midX, y: view.bounds.midY)
        content.transform = CGAffineTransform(rotationAngle: turn)
    }

    /// How far an orientation's content is turned clockwise from portrait.
    private func angle(_ orientation: UIInterfaceOrientation) -> CGFloat {
        switch orientation {
        case .landscapeRight: .pi / 2
        case .portraitUpsideDown: .pi
        case .landscapeLeft: -.pi / 2
        default: 0
        }
    }

    override var supportedInterfaceOrientations: UIInterfaceOrientationMask {
        allowed
    }
    override var prefersStatusBarHidden: Bool { true }
    override var prefersHomeIndicatorAutoHidden: Bool { true }
}

@_cdecl("idared_movie_play")
public func idaredMoviePlay(
    _ path: UnsafePointer<CChar>,
    _ controls: Bool,
    _ orientation: Int32,
    _ passesTouches: Bool,
    _ repeats: Bool,
) {
    idaredMovieStop()
    guard let presenter = topViewController() else {
        return
    }
    let item = AVPlayerItem(url: URL(fileURLWithPath: String(cString: path)))
    let controller = MovieViewController()
    controller.player.player = AVPlayer(playerItem: item)
    controller.controls = controls
    controller.orientation =
        UIInterfaceOrientation(rawValue: Int(orientation)) ?? .unknown
    controller.allowed = presenter.supportedInterfaceOrientations
    Movie.endObserver = NotificationCenter.default.addObserver(
        forName: .AVPlayerItemDidPlayToEndTime,
        object: item,
        queue: .main,
    ) { [weak player = controller.player.player] _ in
        guard repeats, let player else {
            idaredMovieStop()
            return
        }
        player.seek(to: .zero)
        player.play()
    }
    Movie.controller = controller
    let window = presenter.view.window?.windowScene.map {
        MovieWindow(windowScene: $0)
    } ?? MovieWindow(frame: UIScreen.main.bounds)
    window.passesTouches = passesTouches
    // Above SDL's window (normal + 2), so it can't cover the movie.
    let below = presenter.view.window?.windowLevel ?? .normal
    window.windowLevel = UIWindow.Level(rawValue: below.rawValue + 1)
    window.rootViewController = controller
    window.isHidden = false
    Movie.window = window
    controller.player.player?.play()
}

/// Whether the movie has ended, been closed by the user, or been stopped.
@_cdecl("idared_movie_finished")
public func idaredMovieFinished() -> Bool {
    Movie.controller == nil
}

@_cdecl("idared_movie_stop")
public func idaredMovieStop() {
    if let observer = Movie.endObserver {
        NotificationCenter.default.removeObserver(observer)
        Movie.endObserver = nil
    }
    guard let controller = Movie.controller else {
        return
    }
    Movie.controller = nil
    controller.player.player?.pause()
    Movie.window?.isHidden = true
    Movie.window?.rootViewController = nil
    Movie.window = nil
}

/// The movie's time in seconds, or 0 if there isn't one.
@_cdecl("idared_movie_time")
public func idaredMovieTime() -> Double {
    guard let time = Movie.controller?.player.player?.currentTime(),
          time.isNumeric else {
        return 0
    }
    return time.seconds
}

@_cdecl("idared_movie_seek")
public func idaredMovieSeek(_ seconds: Double) {
    let time = CMTime(seconds: seconds, preferredTimescale: 600)
    Movie.controller?.player.player?.seek(
        to: time,
        toleranceBefore: .zero,
        toleranceAfter: .zero,
    )
}

@_cdecl("idared_movie_set_paused")
public func idaredMovieSetPaused(_ paused: Bool) {
    guard let player = Movie.controller?.player.player else {
        return
    }
    if paused {
        player.pause()
    } else {
        player.play()
    }
}

/// Shows the movie in the game's view, given its corners in the window's
/// points, or hides it while that view isn't on screen.
@_cdecl("idared_movie_frame")
public func idaredMovieFrame(
    _ x0: Double,
    _ y0: Double,
    _ x1: Double,
    _ y1: Double,
    _ x2: Double,
    _ y2: Double,
    _ visible: Bool,
) {
    guard let controller = Movie.controller else {
        return
    }
    Movie.window?.isHidden = !visible
    let corners = (
        CGPoint(x: x0, y: y0),
        CGPoint(x: x1, y: y1),
        CGPoint(x: x2, y: y2),
    )
    if visible && controller.embedded.map({ $0 != corners }) ?? true {
        controller.embedded = corners
    }
}

/// SDL's view controller, or whatever it's presenting.
private func topViewController() -> UIViewController? {
    let windows = UIApplication.shared.connectedScenes
        .compactMap { $0 as? UIWindowScene }
        .flatMap { $0.windows }
    // Not SDL's launch screen or another window that's key.
    let sdl: AnyClass? = NSClassFromString("SDL_uikitviewcontroller")
    var top = windows.lazy.compactMap { $0.rootViewController }
        .first { sdl != nil && $0.isKind(of: sdl!) }
        ?? (windows.first { $0.isKeyWindow } ?? windows.first)?
        .rootViewController
    while let presented = top?.presentedViewController {
        top = presented
    }
    return top
}
